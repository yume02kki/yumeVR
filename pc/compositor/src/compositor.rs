//! Every Vulkan object here is created by the compositor on its own device and destroyed by it.
//! The file descriptors it is given must be image memory exported by the same graphics card, with
//! the size and memory type that come with them. A wrong descriptor is refused by Vulkan, not
//! used.

use crate::layout::{Area, area_for_view, is_inside, without_alpha};
use crate::overlay_pass::{
    DrawnOnTop, EyeDraw, GameLayer, LayerDraw, OverlayPass, SourceSets, destroy_source_sets,
    layer_bytes, memory_type_in,
};
use crate::squeeze_pass::{EyeSqueeze, NO_SQUEEZE, SqueezePass};
use ash::vk;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};

const RGBA_SRGB: u32 = 43;
const BGRA_SRGB: u32 = 50;
const LARGEST_SIDE: u32 = 16_384;
const BLACK: vk::ClearColorValue = vk::ClearColorValue {
    float32: [0.0, 0.0, 0.0, 1.0],
};
const WHOLE_IMAGE: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: 1,
};
const MOST_LAYERS: u32 = 2;
const EVERY_LAYER: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: vk::REMAINING_ARRAY_LAYERS,
};
const ONE_LAYER: vk::ImageSubresourceLayers = vk::ImageSubresourceLayers {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    mip_level: 0,
    base_array_layer: 0,
    layer_count: 1,
};

#[derive(Debug)]
pub enum CompositorError {
    NoGraphicsCard,
    BadSwapchain,
    UnknownImage,
    BadView,
    Vulkan(String),
}

impl From<vk::Result> for CompositorError {
    fn from(error: vk::Result) -> CompositorError {
        CompositorError::Vulkan(format!("{error:?}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwapchainKey {
    pub game: u64,
    pub handle: u64,
}

pub struct SourceImages {
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub vulkan_format: u32,
    pub memory_size: u64,
    pub memory_type: u32,
    pub files: Vec<OwnedFd>,
}

pub struct SharedFrame {
    pub width: u32,
    pub height: u32,
    pub vulkan_format: u32,
    pub memory_size: u64,
    pub memory_type: u32,
    pub card: [u8; 16],
    pub file: OwnedFd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceView {
    pub swapchain: SwapchainKey,
    pub image: u32,
    pub layer: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub struct Compositor {
    instance: ash::Instance,
    device: ash::Device,
    physical_device: vk::PhysicalDevice,
    queue: vk::Queue,
    queue_family: u32,
    command_pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    /// The size of the frame that is sent.
    width: u32,
    height: u32,
    /// Everything is drawn into this picture first. It can be bigger than the frame.
    drawn: vk::Image,
    drawn_memory: vk::DeviceMemory,
    drawn_width: u32,
    drawn_height: u32,
    squeeze: Option<SqueezePass>,
    frame: vk::Image,
    frame_memory: vk::DeviceMemory,
    frame_memory_size: u64,
    frame_memory_type: u32,
    frame_is_with_the_encoder: bool,
    readback: vk::Buffer,
    readback_memory: vk::DeviceMemory,
    overlay: Option<OverlayPass>,
    swapchains: Vec<Imported>,
}

struct Imported {
    key: SwapchainKey,
    width: u32,
    height: u32,
    layers: u32,
    images: Vec<vk::Image>,
    memories: Vec<vk::DeviceMemory>,
    sets: SourceSets,
}

#[derive(Clone, Copy, PartialEq)]
enum Output {
    Bytes,
    Encoder,
}

struct Blit {
    image: vk::Image,
    layer: u32,
    from: Area,
    to: Area,
}

impl Compositor {
    /// The frame that is sent is the picture as it is drawn, `width` by `height`.
    pub fn new(width: u32, height: u32) -> Result<Compositor, CompositorError> {
        Compositor::squeezing((width, height), (width, height), vec![NO_SQUEEZE])
    }

    /// The picture is drawn at one size and sent at a smaller one. `eyes` says how each eye,
    /// from left to right, is squeezed on the way.
    pub fn squeezing(
        drawn: (u32, u32),
        sent: (u32, u32),
        eyes: Vec<EyeSqueeze>,
    ) -> Result<Compositor, CompositorError> {
        let (width, height) = sent;
        let entry = ash::Entry::linked();
        let application = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
        let instance_info = vk::InstanceCreateInfo::default().application_info(&application);
        let instance = unsafe { entry.create_instance(&instance_info, None) }?;
        let physical_devices = unsafe { instance.enumerate_physical_devices() }?;
        let Some(physical_device) = physical_devices.first().copied() else {
            return Err(CompositorError::NoGraphicsCard);
        };
        let Some(queue_family) = graphics_queue_family(&instance, physical_device) else {
            return Err(CompositorError::NoGraphicsCard);
        };
        let priorities = [1.0];
        let queue_info = vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family)
            .queue_priorities(&priorities);
        let queue_infos = [queue_info];
        let extensions = [ash::khr::external_memory_fd::NAME.as_ptr()];
        let device_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queue_infos)
            .enabled_extension_names(&extensions);
        let device = unsafe { instance.create_device(physical_device, &device_info, None) }?;
        let queue = unsafe { device.get_device_queue(queue_family, 0) };
        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(queue_family)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        let command_pool = unsafe { device.create_command_pool(&pool_info, None) }?;
        let buffer_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let commands = unsafe { device.allocate_command_buffers(&buffer_info) }?[0];
        let mut compositor = Compositor {
            instance,
            device,
            physical_device,
            queue,
            queue_family,
            command_pool,
            commands,
            width,
            height,
            drawn: vk::Image::null(),
            drawn_memory: vk::DeviceMemory::null(),
            drawn_width: drawn.0,
            drawn_height: drawn.1,
            squeeze: None,
            frame: vk::Image::null(),
            frame_memory: vk::DeviceMemory::null(),
            frame_memory_size: 0,
            frame_memory_type: 0,
            frame_is_with_the_encoder: false,
            readback: vk::Buffer::null(),
            readback_memory: vk::DeviceMemory::null(),
            overlay: None,
            swapchains: Vec::new(),
        };
        compositor.create_frame()?;
        compositor.create_drawn()?;
        compositor.create_readback()?;
        compositor.overlay = Some(OverlayPass::new(
            &compositor.device,
            compositor.memory_types(),
            compositor.drawn,
            drawn.0,
            drawn.1,
        )?);
        compositor.squeeze = Some(SqueezePass::new(
            &compositor.device,
            compositor.drawn,
            compositor.frame,
            width,
            height,
            eyes,
        )?);
        Ok(compositor)
    }

    pub fn add_swapchain(
        &mut self,
        key: SwapchainKey,
        source: SourceImages,
    ) -> Result<(), CompositorError> {
        let known_format = source.vulkan_format == RGBA_SRGB || source.vulkan_format == BGRA_SRGB;
        let has_a_size = source.width > 0 && source.height > 0;
        let fits = source.width <= LARGEST_SIDE && source.height <= LARGEST_SIDE;
        let has_layers = source.layers >= 1 && source.layers <= MOST_LAYERS;
        if !known_format || !has_a_size || !fits || !has_layers || source.files.is_empty() {
            return Err(CompositorError::BadSwapchain);
        }
        self.remove_swapchain(key);
        let mut imported = Imported {
            key,
            width: source.width,
            height: source.height,
            layers: source.layers,
            images: Vec::new(),
            memories: Vec::new(),
            sets: SourceSets::NONE,
        };
        let format = vk::Format::from_raw(source.vulkan_format as i32);
        let mut outcome = self.import(&mut imported, source);
        if outcome.is_ok()
            && let Some(pass) = &self.overlay
        {
            let layers = imported.layers;
            match pass.source_sets(&self.device, &imported.images, format, layers) {
                Ok(sets) => imported.sets = sets,
                Err(error) => outcome = Err(error),
            }
        }
        if outcome.is_err() {
            self.destroy(&imported);
            return outcome;
        }
        self.swapchains.push(imported);
        Ok(())
    }

    pub fn remove_swapchain(&mut self, key: SwapchainKey) {
        let found = self.swapchains.iter().position(|known| known.key == key);
        if let Some(index) = found {
            let removed = self.swapchains.remove(index);
            self.destroy(&removed);
        }
    }

    pub fn remove_game(&mut self, game: u64) {
        let mut kept = Vec::new();
        for swapchain in self.swapchains.drain(..) {
            if swapchain.key.game == game {
                destroy_imported(&self.device, &swapchain);
            } else {
                kept.push(swapchain);
            }
        }
        self.swapchains = kept;
    }

    pub fn merge(
        &mut self,
        views: &[SourceView],
        on_top: &[DrawnOnTop],
    ) -> Result<Vec<u8>, CompositorError> {
        self.merge_and_wait(views, on_top, Output::Bytes)?;
        self.read_frame()
    }

    pub fn merge_for_the_encoder(
        &mut self,
        views: &[SourceView],
        on_top: &[DrawnOnTop],
    ) -> Result<(), CompositorError> {
        self.merge_and_wait(views, on_top, Output::Encoder)
    }

    pub fn set_overlay_picture(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), CompositorError> {
        let Some(overlay) = &mut self.overlay else {
            return Err(CompositorError::NoGraphicsCard);
        };
        overlay.set_picture(&self.device, width, height, rgba)
    }

    pub fn share_frame(&self) -> Result<SharedFrame, CompositorError> {
        let export_info = vk::MemoryGetFdInfoKHR::default()
            .memory(self.frame_memory)
            .handle_type(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD);
        let exporter = ash::khr::external_memory_fd::Device::new(&self.instance, &self.device);
        let file = unsafe { exporter.get_memory_fd(&export_info) }?;
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        unsafe {
            self.instance
                .get_physical_device_properties2(self.physical_device, &mut properties)
        };
        Ok(SharedFrame {
            width: self.width,
            height: self.height,
            vulkan_format: RGBA_SRGB,
            memory_size: self.frame_memory_size,
            memory_type: self.frame_memory_type,
            card: id.device_uuid,
            file: unsafe { OwnedFd::from_raw_fd(file) },
        })
    }

    fn merge_and_wait(
        &mut self,
        views: &[SourceView],
        on_top: &[DrawnOnTop],
        output: Output,
    ) -> Result<(), CompositorError> {
        let mut blits = Vec::new();
        for (index, view) in views.iter().enumerate() {
            let (width, height) = (self.drawn_width, self.drawn_height);
            let to = area_for_view(index as u32, views.len() as u32, width, height);
            blits.push(self.blit_for(view, to)?);
        }
        self.record(&blits, on_top, output)?;
        let command_list = [self.commands];
        let submit = vk::SubmitInfo::default().command_buffers(&command_list);
        unsafe {
            self.device
                .queue_submit(self.queue, &[submit], vk::Fence::null())?;
            self.device.queue_wait_idle(self.queue)?;
        }
        self.frame_is_with_the_encoder = output == Output::Encoder;
        Ok(())
    }

    fn swapchain_shown_by(&self, view: &SourceView) -> Result<&Imported, CompositorError> {
        let found = self
            .swapchains
            .iter()
            .find(|known| known.key == view.swapchain);
        let Some(swapchain) = found else {
            return Err(CompositorError::UnknownImage);
        };
        if view.image as usize >= swapchain.images.len() {
            return Err(CompositorError::UnknownImage);
        }
        let shown = Area {
            x: view.x,
            y: view.y,
            width: view.width,
            height: view.height,
        };
        if !is_inside(shown, swapchain.width, swapchain.height) {
            return Err(CompositorError::BadView);
        }
        if view.layer >= swapchain.layers {
            return Err(CompositorError::BadView);
        }
        Ok(swapchain)
    }

    fn blit_for(&self, view: &SourceView, to: Area) -> Result<Blit, CompositorError> {
        let swapchain = self.swapchain_shown_by(view)?;
        let from = Area {
            x: view.x,
            y: view.y,
            width: view.width,
            height: view.height,
        };
        Ok(Blit {
            image: swapchain.images[view.image as usize],
            layer: view.layer,
            from,
            to,
        })
    }

    fn layer_draws(&self, layers: &[GameLayer], sampled: &mut Vec<vk::Image>) -> Vec<LayerDraw> {
        let mut draws = Vec::new();
        for layer in layers {
            let view = &layer.source;
            let Ok(swapchain) = self.swapchain_shown_by(view) else {
                continue;
            };
            let set_index = (view.image * swapchain.layers + view.layer) as usize;
            let Some(set) = swapchain.sets.sets.get(set_index) else {
                continue;
            };
            let image = swapchain.images[view.image as usize];
            if !sampled.contains(&image) {
                sampled.push(image);
            }
            draws.push(LayerDraw {
                set: *set,
                bytes: layer_bytes(layer, swapchain.width, swapchain.height),
            });
        }
        draws
    }

    fn record(
        &mut self,
        blits: &[Blit],
        on_top: &[DrawnOnTop],
        output: Output,
    ) -> Result<(), CompositorError> {
        let mut eyes = Vec::new();
        let mut sampled: Vec<vk::Image> = Vec::new();
        for (eye, drawn) in on_top.iter().enumerate() {
            let (width, height) = (self.drawn_width, self.drawn_height);
            let area = area_for_view(eye as u32, on_top.len() as u32, width, height);
            eyes.push(EyeDraw {
                area,
                layers: self.layer_draws(&drawn.layers, &mut sampled),
                menu: &drawn.menu,
            });
        }
        let mut sources = sampled.clone();
        for blit in blits {
            if !sources.contains(&blit.image) {
                sources.push(blit.image);
            }
        }
        let copied_from = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
        let read_by_shaders = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        let mut show_to_shaders = Vec::new();
        let mut hide_from_shaders = Vec::new();
        for image in &sampled {
            show_to_shaders.push(layout_change(*image, copied_from, read_by_shaders));
            hide_from_shaders.push(layout_change(*image, read_by_shaders, copied_from));
        }
        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        let copied_into = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
        let drawn_to_copy_into =
            picture_change(self.drawn, vk::ImageLayout::UNDEFINED, copied_into);
        let drawn_to_squeeze = picture_change(self.drawn, copied_into, read_by_shaders);
        let drawn_into = vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL;
        let read_from = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
        let mut frame_to_draw_into = self.frame_change(vk::ImageLayout::UNDEFINED, drawn_into);
        if self.frame_is_with_the_encoder {
            frame_to_draw_into = self
                .frame_change(read_from, drawn_into)
                .src_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                .dst_queue_family_index(self.queue_family);
        }
        let mut frame_to_read_from = self.frame_change(drawn_into, read_from);
        if output == Output::Encoder {
            frame_to_read_from = frame_to_read_from
                .src_queue_family_index(self.queue_family)
                .dst_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL);
        }
        let mut take_from_the_game = Vec::new();
        let mut give_back_to_the_game = Vec::new();
        for source in &sources {
            let ours = self.queue_family;
            let theirs = vk::QUEUE_FAMILY_EXTERNAL;
            take_from_the_game.push(source_change(*source, theirs, ours));
            give_back_to_the_game.push(source_change(*source, ours, theirs));
        }
        unsafe {
            self.device
                .begin_command_buffer(self.commands, &begin_info)?;
            self.change(&[frame_to_draw_into, drawn_to_copy_into]);
            self.change(&take_from_the_game);
            self.device.cmd_clear_color_image(
                self.commands,
                self.drawn,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &BLACK,
                &[WHOLE_IMAGE],
            );
            for blit in blits {
                self.device.cmd_blit_image(
                    self.commands,
                    blit.image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    self.drawn,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[blit_region(blit)],
                    vk::Filter::LINEAR,
                );
            }
            if let Some(pass) = &mut self.overlay {
                pass.copy_new_picture(&self.device, self.commands);
            }
            self.change(&show_to_shaders);
            if let Some(pass) = &self.overlay
                && !eyes.is_empty()
            {
                pass.draw(&self.device, self.commands, &eyes);
            }
            self.change(&hide_from_shaders);
            self.change(&give_back_to_the_game);
            self.change(&[drawn_to_squeeze]);
            if let Some(pass) = &self.squeeze {
                pass.draw(&self.device, self.commands);
            }
            self.change(&[frame_to_read_from]);
            if output == Output::Bytes {
                self.device.cmd_copy_image_to_buffer(
                    self.commands,
                    self.frame,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    self.readback,
                    &[self.whole_frame_copy()],
                );
            }
            self.device.end_command_buffer(self.commands)?;
        }
        Ok(())
    }

    unsafe fn change(&self, changes: &[vk::ImageMemoryBarrier]) {
        if changes.is_empty() {
            return;
        }
        unsafe {
            self.device.cmd_pipeline_barrier(
                self.commands,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                changes,
            );
        }
    }

    fn frame_change(
        &self,
        from: vk::ImageLayout,
        to: vk::ImageLayout,
    ) -> vk::ImageMemoryBarrier<'static> {
        vk::ImageMemoryBarrier::default()
            .old_layout(from)
            .new_layout(to)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(
                vk::AccessFlags::TRANSFER_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
            )
            .image(self.frame)
            .subresource_range(WHOLE_IMAGE)
    }

    fn whole_frame_copy(&self) -> vk::BufferImageCopy {
        vk::BufferImageCopy {
            buffer_offset: 0,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: ONE_LAYER,
            image_offset: vk::Offset3D { x: 0, y: 0, z: 0 },
            image_extent: vk::Extent3D {
                width: self.width,
                height: self.height,
                depth: 1,
            },
        }
    }

    fn read_frame(&self) -> Result<Vec<u8>, CompositorError> {
        let size = self.readback_size();
        let flags = vk::MemoryMapFlags::empty();
        let rgb = unsafe {
            let start = self
                .device
                .map_memory(self.readback_memory, 0, size, flags)?;
            let rgba = std::slice::from_raw_parts(start.cast::<u8>(), size as usize);
            let rgb = without_alpha(rgba);
            self.device.unmap_memory(self.readback_memory);
            rgb
        };
        Ok(rgb)
    }

    fn readback_size(&self) -> u64 {
        self.width as u64 * self.height as u64 * 4
    }

    fn create_frame(&mut self) -> Result<(), CompositorError> {
        let usage = vk::ImageUsageFlags::SAMPLED
            | vk::ImageUsageFlags::TRANSFER_DST
            | vk::ImageUsageFlags::TRANSFER_SRC
            | vk::ImageUsageFlags::COLOR_ATTACHMENT;
        let mut shared_info = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD);
        let image_info = image_info(self.width, self.height, RGBA_SRGB, usage)
            .flags(vk::ImageCreateFlags::MUTABLE_FORMAT)
            .push_next(&mut shared_info);
        self.frame = unsafe { self.device.create_image(&image_info, None) }?;
        let needs = unsafe { self.device.get_image_memory_requirements(self.frame) };
        let wanted = vk::MemoryPropertyFlags::DEVICE_LOCAL;
        let Some(memory_type) = self.memory_type_for(needs, wanted) else {
            return Err(CompositorError::NoGraphicsCard);
        };
        let mut export_info = vk::ExportMemoryAllocateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD);
        let mut only_for_this_image = vk::MemoryDedicatedAllocateInfo::default().image(self.frame);
        let memory_info = vk::MemoryAllocateInfo::default()
            .push_next(&mut export_info)
            .push_next(&mut only_for_this_image)
            .allocation_size(needs.size)
            .memory_type_index(memory_type);
        self.frame_memory = unsafe { self.device.allocate_memory(&memory_info, None) }?;
        self.frame_memory_size = needs.size;
        self.frame_memory_type = memory_type;
        unsafe {
            self.device
                .bind_image_memory(self.frame, self.frame_memory, 0)
        }?;
        Ok(())
    }

    /// The picture everything is drawn into. Only this program uses it, so it is not shared.
    fn create_drawn(&mut self) -> Result<(), CompositorError> {
        let usage = vk::ImageUsageFlags::SAMPLED
            | vk::ImageUsageFlags::TRANSFER_DST
            | vk::ImageUsageFlags::COLOR_ATTACHMENT;
        let image_info = image_info(self.drawn_width, self.drawn_height, RGBA_SRGB, usage);
        self.drawn = unsafe { self.device.create_image(&image_info, None) }?;
        let needs = unsafe { self.device.get_image_memory_requirements(self.drawn) };
        self.drawn_memory = self.allocate(needs, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
        unsafe {
            self.device
                .bind_image_memory(self.drawn, self.drawn_memory, 0)
        }?;
        Ok(())
    }

    fn create_readback(&mut self) -> Result<(), CompositorError> {
        let buffer_info = vk::BufferCreateInfo::default()
            .size(self.readback_size())
            .usage(vk::BufferUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        self.readback = unsafe { self.device.create_buffer(&buffer_info, None) }?;
        let needs = unsafe { self.device.get_buffer_memory_requirements(self.readback) };
        let readable =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let fast_to_read = readable | vk::MemoryPropertyFlags::HOST_CACHED;
        self.readback_memory = match self.allocate(needs, fast_to_read) {
            Ok(memory) => memory,
            Err(_) => self.allocate(needs, readable)?,
        };
        unsafe {
            self.device
                .bind_buffer_memory(self.readback, self.readback_memory, 0)
        }?;
        Ok(())
    }

    fn allocate(
        &self,
        needs: vk::MemoryRequirements,
        wanted: vk::MemoryPropertyFlags,
    ) -> Result<vk::DeviceMemory, CompositorError> {
        let Some(memory_type) = self.memory_type_for(needs, wanted) else {
            return Err(CompositorError::NoGraphicsCard);
        };
        let memory_info = vk::MemoryAllocateInfo::default()
            .allocation_size(needs.size)
            .memory_type_index(memory_type);
        Ok(unsafe { self.device.allocate_memory(&memory_info, None) }?)
    }

    fn memory_types(&self) -> vk::PhysicalDeviceMemoryProperties {
        unsafe {
            self.instance
                .get_physical_device_memory_properties(self.physical_device)
        }
    }

    fn memory_type_for(
        &self,
        needs: vk::MemoryRequirements,
        wanted: vk::MemoryPropertyFlags,
    ) -> Option<u32> {
        memory_type_in(&self.memory_types(), needs, wanted)
    }

    fn import(&self, imported: &mut Imported, source: SourceImages) -> Result<(), CompositorError> {
        let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT
            | vk::ImageUsageFlags::SAMPLED
            | vk::ImageUsageFlags::TRANSFER_SRC
            | vk::ImageUsageFlags::TRANSFER_DST;
        for file in source.files {
            let mut shared_info = vk::ExternalMemoryImageCreateInfo::default()
                .handle_types(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD);
            let image_info = image_info(source.width, source.height, source.vulkan_format, usage)
                .array_layers(source.layers)
                .push_next(&mut shared_info);
            let image = unsafe { self.device.create_image(&image_info, None) }?;
            imported.images.push(image);
            let mut import_info = vk::ImportMemoryFdInfoKHR::default()
                .handle_type(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD)
                .fd(file.as_raw_fd());
            let mut only_for_this_image = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let memory_info = vk::MemoryAllocateInfo::default()
                .push_next(&mut import_info)
                .push_next(&mut only_for_this_image)
                .allocation_size(source.memory_size)
                .memory_type_index(source.memory_type);
            let memory = unsafe { self.device.allocate_memory(&memory_info, None) }?;
            let _now_owned_by_vulkan = file.into_raw_fd();
            imported.memories.push(memory);
            unsafe { self.device.bind_image_memory(image, memory, 0) }?;
        }
        Ok(())
    }

    fn destroy(&self, imported: &Imported) {
        destroy_imported(&self.device, imported);
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        for swapchain in &self.swapchains {
            destroy_imported(&self.device, swapchain);
        }
        unsafe {
            let _ = self.device.device_wait_idle();
            if let Some(overlay) = &mut self.overlay {
                overlay.destroy(&self.device);
            }
            if let Some(squeeze) = &mut self.squeeze {
                squeeze.destroy(&self.device);
            }
            self.device.destroy_image(self.drawn, None);
            self.device.free_memory(self.drawn_memory, None);
            self.device.destroy_buffer(self.readback, None);
            self.device.free_memory(self.readback_memory, None);
            self.device.destroy_image(self.frame, None);
            self.device.free_memory(self.frame_memory, None);
            self.device.destroy_command_pool(self.command_pool, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

fn destroy_imported(device: &ash::Device, imported: &Imported) {
    destroy_source_sets(device, &imported.sets);
    unsafe {
        for image in &imported.images {
            device.destroy_image(*image, None);
        }
        for memory in &imported.memories {
            device.free_memory(*memory, None);
        }
    }
}

fn graphics_queue_family(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
) -> Option<u32> {
    let families = unsafe { instance.get_physical_device_queue_family_properties(physical_device) };
    let found = families
        .iter()
        .position(|family| family.queue_flags.contains(vk::QueueFlags::GRAPHICS));
    found.map(|index| index as u32)
}

fn image_info(
    width: u32,
    height: u32,
    vulkan_format: u32,
    usage: vk::ImageUsageFlags,
) -> vk::ImageCreateInfo<'static> {
    let size = vk::Extent3D {
        width,
        height,
        depth: 1,
    };
    vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(vk::Format::from_raw(vulkan_format as i32))
        .extent(size)
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
}

fn source_change(
    image: vk::Image,
    from_family: u32,
    to_family: u32,
) -> vk::ImageMemoryBarrier<'static> {
    vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
        .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
        .src_queue_family_index(from_family)
        .dst_queue_family_index(to_family)
        .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
        .image(image)
        .subresource_range(EVERY_LAYER)
}

/// For a picture only this program uses.
fn picture_change(
    image: vk::Image,
    from: vk::ImageLayout,
    to: vk::ImageLayout,
) -> vk::ImageMemoryBarrier<'static> {
    let any_use = vk::AccessFlags::TRANSFER_WRITE
        | vk::AccessFlags::COLOR_ATTACHMENT_WRITE
        | vk::AccessFlags::SHADER_READ;
    vk::ImageMemoryBarrier::default()
        .old_layout(from)
        .new_layout(to)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .src_access_mask(any_use)
        .dst_access_mask(any_use)
        .image(image)
        .subresource_range(WHOLE_IMAGE)
}

fn layout_change(
    image: vk::Image,
    from: vk::ImageLayout,
    to: vk::ImageLayout,
) -> vk::ImageMemoryBarrier<'static> {
    vk::ImageMemoryBarrier::default()
        .old_layout(from)
        .new_layout(to)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .src_access_mask(vk::AccessFlags::TRANSFER_READ | vk::AccessFlags::SHADER_READ)
        .dst_access_mask(vk::AccessFlags::TRANSFER_READ | vk::AccessFlags::SHADER_READ)
        .image(image)
        .subresource_range(EVERY_LAYER)
}

fn blit_region(blit: &Blit) -> vk::ImageBlit {
    let mut from_layer = ONE_LAYER;
    from_layer.base_array_layer = blit.layer;
    vk::ImageBlit {
        src_subresource: from_layer,
        src_offsets: corners(blit.from),
        dst_subresource: ONE_LAYER,
        dst_offsets: corners(blit.to),
    }
}

fn corners(area: Area) -> [vk::Offset3D; 2] {
    let top_left = vk::Offset3D {
        x: area.x as i32,
        y: area.y as i32,
        z: 0,
    };
    let bottom_right = vk::Offset3D {
        x: (area.x + area.width) as i32,
        y: (area.y + area.height) as i32,
        z: 1,
    };
    [top_left, bottom_right]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay_pass::OverlayQuad;

    const SENT_WIDTH: u32 = 200;
    const HEIGHT: u32 = 100;
    const PICTURE_WIDTH: u32 = 64;
    /// The picture is white left of this and black right of it.
    const WHITE_ENDS_AT: u32 = 24;

    /// A menu that fills the eye, so the frame shows the menu's picture and nothing else.
    fn whole_eye() -> DrawnOnTop {
        let mut picture_from_quad = [0.0; 16];
        picture_from_quad[0] = 2.0;
        picture_from_quad[5] = -2.0;
        picture_from_quad[10] = 1.0;
        picture_from_quad[15] = 1.0;
        let quad = OverlayQuad {
            picture_from_quad,
            dot: [0.0; 4],
            color: [1.0, 0.0, 0.0, 0.0],
        };
        DrawnOnTop {
            layers: Vec::new(),
            menu: vec![quad],
        }
    }

    fn white_then_black() -> Vec<u8> {
        let mut rgba = Vec::new();
        for x in 0..PICTURE_WIDTH {
            let shade = if x < WHITE_ENDS_AT { 255 } else { 0 };
            rgba.extend_from_slice(&[shade, shade, shade, 255]);
        }
        rgba
    }

    /// How bright the sent frame is at `x`, in its middle row.
    fn sent_at(compositor: &mut Compositor, x: u32) -> u8 {
        let picture = white_then_black();
        compositor
            .set_overlay_picture(PICTURE_WIDTH, 1, &picture)
            .unwrap();
        let rgb = compositor.merge(&[], &[whole_eye()]).unwrap();
        rgb[((HEIGHT / 2 * SENT_WIDTH + x) * 3) as usize]
    }

    #[test]
    fn without_a_squeeze_the_frame_is_the_picture_as_drawn() {
        let Ok(mut compositor) = Compositor::new(SENT_WIDTH, HEIGHT) else {
            println!("skipped: Vulkan did not start");
            return;
        };

        assert!(sent_at(&mut compositor, 70) > 200);
        assert!(sent_at(&mut compositor, 80) < 50);
    }

    #[test]
    fn a_squeezed_frame_has_the_edge_of_the_picture_narrower() {
        // The first quarter keeps 0.6 of its width, so white ends at 0.25 * 0.6 + 0.125 * 1.4
        // of the frame: pixel 65 and not pixel 75.
        let across = [0.25, 0.5, 1.4, 0.6];
        let squeeze = [across, [0.0, 1.0, 1.0, 1.0]].concat();
        let eye: EyeSqueeze = squeeze.try_into().unwrap();
        let Ok(mut compositor) =
            Compositor::squeezing((280, HEIGHT), (SENT_WIDTH, HEIGHT), vec![eye])
        else {
            println!("skipped: Vulkan did not start");
            return;
        };

        assert!(sent_at(&mut compositor, 60) > 200);
        assert!(sent_at(&mut compositor, 70) < 50);
    }
}
