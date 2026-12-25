//! Every Vulkan object here is created on the compositor's device and destroyed by `destroy`,
//! which the compositor calls before it destroys the device. The frame it draws into is the
//! compositor's own and outlives this pass. Picture bytes are checked against the picture's size
//! before they are copied into mapped memory.

use crate::compositor::CompositorError;
use crate::layout::Area;
use ash::vk;

const VERTEX_SHADER: &[u8] = include_bytes!("../shaders/overlay_vert.spv");
const FRAGMENT_SHADER: &[u8] = include_bytes!("../shaders/overlay_frag.spv");
const FORMAT: vk::Format = vk::Format::R8G8B8A8_SRGB;
const NUMBERS_IN_A_QUAD: usize = 24;
const QUAD_BYTES: u32 = NUMBERS_IN_A_QUAD as u32 * 4;
const CORNERS_DRAWN: u32 = 6;
const WHOLE_PICTURE: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: 1,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayQuad {
    pub picture_from_quad: [f32; 16],
    pub dot: [f32; 4],
    pub color: [f32; 4],
}

struct Picture {
    width: u32,
    height: u32,
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    staging: vk::Buffer,
    staging_memory: vk::DeviceMemory,
}

pub(crate) struct OverlayPass {
    memory_types: vk::PhysicalDeviceMemoryProperties,
    width: u32,
    height: u32,
    render_pass: vk::RenderPass,
    frame_view: vk::ImageView,
    framebuffer: vk::Framebuffer,
    sampler: vk::Sampler,
    set_layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    picture: Option<Picture>,
    picture_waits_to_be_copied: bool,
}

pub(crate) fn memory_type_in(
    memory_types: &vk::PhysicalDeviceMemoryProperties,
    needs: vk::MemoryRequirements,
    wanted: vk::MemoryPropertyFlags,
) -> Option<u32> {
    for index in 0..memory_types.memory_type_count {
        let is_allowed = needs.memory_type_bits & (1 << index) != 0;
        let flags = memory_types.memory_types[index as usize].property_flags;
        if is_allowed && flags.contains(wanted) {
            return Some(index);
        }
    }
    None
}

impl OverlayPass {
    pub fn new(
        device: &ash::Device,
        memory_types: vk::PhysicalDeviceMemoryProperties,
        frame: vk::Image,
        width: u32,
        height: u32,
    ) -> Result<OverlayPass, CompositorError> {
        let mut pass = OverlayPass {
            memory_types,
            width,
            height,
            render_pass: vk::RenderPass::null(),
            frame_view: vk::ImageView::null(),
            framebuffer: vk::Framebuffer::null(),
            sampler: vk::Sampler::null(),
            set_layout: vk::DescriptorSetLayout::null(),
            pool: vk::DescriptorPool::null(),
            set: vk::DescriptorSet::null(),
            pipeline_layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
            picture: None,
            picture_waits_to_be_copied: false,
        };
        pass.create_render_pass(device)?;
        pass.create_framebuffer(device, frame)?;
        pass.create_picture_slot(device)?;
        pass.create_pipeline(device)?;
        Ok(pass)
    }

    fn create_render_pass(&mut self, device: &ash::Device) -> Result<(), CompositorError> {
        let between_copies = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
        let frame = vk::AttachmentDescription::default()
            .format(FORMAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(between_copies)
            .final_layout(between_copies);
        let drawn_into = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let subpass = vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&drawn_into);
        let drawing =
            vk::AccessFlags::COLOR_ATTACHMENT_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE;
        let copying = vk::AccessFlags::TRANSFER_READ | vk::AccessFlags::TRANSFER_WRITE;
        let after_the_games = vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::TRANSFER)
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(copying)
            .dst_access_mask(drawing);
        let before_the_frame_leaves = vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_stage_mask(vk::PipelineStageFlags::TRANSFER)
            .src_access_mask(drawing)
            .dst_access_mask(copying);
        let attachments = [frame];
        let subpasses = [subpass];
        let dependencies = [after_the_games, before_the_frame_leaves];
        let info = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpasses)
            .dependencies(&dependencies);
        self.render_pass = unsafe { device.create_render_pass(&info, None) }?;
        Ok(())
    }

    fn create_framebuffer(
        &mut self,
        device: &ash::Device,
        frame: vk::Image,
    ) -> Result<(), CompositorError> {
        self.frame_view = create_view(device, frame)?;
        let views = [self.frame_view];
        let info = vk::FramebufferCreateInfo::default()
            .render_pass(self.render_pass)
            .attachments(&views)
            .width(self.width)
            .height(self.height)
            .layers(1);
        self.framebuffer = unsafe { device.create_framebuffer(&info, None) }?;
        Ok(())
    }

    fn create_picture_slot(&mut self, device: &ash::Device) -> Result<(), CompositorError> {
        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        self.sampler = unsafe { device.create_sampler(&sampler_info, None) }?;
        let slots = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
        let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&slots);
        self.set_layout = unsafe { device.create_descriptor_set_layout(&layout_info, None) }?;
        let sizes = [vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)];
        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(1)
            .pool_sizes(&sizes);
        self.pool = unsafe { device.create_descriptor_pool(&pool_info, None) }?;
        let layouts = [self.set_layout];
        let set_info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(self.pool)
            .set_layouts(&layouts);
        self.set = unsafe { device.allocate_descriptor_sets(&set_info) }?[0];
        Ok(())
    }

    fn create_pipeline(&mut self, device: &ash::Device) -> Result<(), CompositorError> {
        let numbers = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .offset(0)
            .size(QUAD_BYTES)];
        let layouts = [self.set_layout];
        let layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&layouts)
            .push_constant_ranges(&numbers);
        self.pipeline_layout = unsafe { device.create_pipeline_layout(&layout_info, None) }?;
        let vertex = create_shader(device, VERTEX_SHADER)?;
        let fragment = match create_shader(device, FRAGMENT_SHADER) {
            Ok(fragment) => fragment,
            Err(error) => {
                unsafe { device.destroy_shader_module(vertex, None) };
                return Err(error);
            }
        };
        let built = self.build_pipeline(device, vertex, fragment);
        unsafe {
            device.destroy_shader_module(vertex, None);
            device.destroy_shader_module(fragment, None);
        }
        self.pipeline = built?;
        Ok(())
    }

    fn build_pipeline(
        &self,
        device: &ash::Device,
        vertex: vk::ShaderModule,
        fragment: vk::ShaderModule,
    ) -> Result<vk::Pipeline, CompositorError> {
        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(vertex)
                .name(c"main"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(fragment)
                .name(c"main"),
        ];
        let no_vertex_buffers = vk::PipelineVertexInputStateCreateInfo::default();
        let triangles = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let one_area = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let filled = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .line_width(1.0);
        let one_sample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let see_through = [vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .alpha_blend_op(vk::BlendOp::ADD)
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blending = vk::PipelineColorBlendStateCreateInfo::default().attachments(&see_through);
        let set_while_drawing = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic =
            vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&set_while_drawing);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&no_vertex_buffers)
            .input_assembly_state(&triangles)
            .viewport_state(&one_area)
            .rasterization_state(&filled)
            .multisample_state(&one_sample)
            .color_blend_state(&blending)
            .dynamic_state(&dynamic)
            .layout(self.pipeline_layout)
            .render_pass(self.render_pass)
            .subpass(0);
        let built =
            unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) };
        match built {
            Ok(pipelines) => Ok(pipelines[0]),
            Err((_, error)) => Err(CompositorError::from(error)),
        }
    }

    pub fn has_a_picture(&self) -> bool {
        self.picture.is_some()
    }

    pub fn set_picture(
        &mut self,
        device: &ash::Device,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), CompositorError> {
        let size = width as u64 * height as u64 * 4;
        if size == 0 || rgba.len() as u64 != size {
            return Err(CompositorError::BadView);
        }
        if self.picture.is_none() {
            let picture = self.create_picture(device, width, height)?;
            self.picture = Some(picture);
        }
        let Some(picture) = &self.picture else {
            return Err(CompositorError::BadView);
        };
        if picture.width != width || picture.height != height {
            return Err(CompositorError::BadView);
        }
        unsafe {
            let flags = vk::MemoryMapFlags::empty();
            let start = device.map_memory(picture.staging_memory, 0, size, flags)?;
            std::ptr::copy_nonoverlapping(rgba.as_ptr(), start.cast::<u8>(), rgba.len());
            device.unmap_memory(picture.staging_memory);
        }
        self.picture_waits_to_be_copied = true;
        Ok(())
    }

    fn create_picture(
        &self,
        device: &ash::Device,
        width: u32,
        height: u32,
    ) -> Result<Picture, CompositorError> {
        let mut picture = Picture {
            width,
            height,
            image: vk::Image::null(),
            memory: vk::DeviceMemory::null(),
            view: vk::ImageView::null(),
            staging: vk::Buffer::null(),
            staging_memory: vk::DeviceMemory::null(),
        };
        let made = self.fill_in(device, &mut picture);
        if let Err(error) = made {
            destroy_picture(device, &picture);
            return Err(error);
        }
        let shown = [vk::DescriptorImageInfo::default()
            .sampler(self.sampler)
            .image_view(picture.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let write = vk::WriteDescriptorSet::default()
            .dst_set(self.set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&shown);
        unsafe { device.update_descriptor_sets(&[write], &[]) };
        Ok(picture)
    }

    fn fill_in(&self, device: &ash::Device, picture: &mut Picture) -> Result<(), CompositorError> {
        let size = vk::Extent3D {
            width: picture.width,
            height: picture.height,
            depth: 1,
        };
        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(FORMAT)
            .extent(size)
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let buffer_info = vk::BufferCreateInfo::default()
            .size(picture.width as u64 * picture.height as u64 * 4)
            .usage(vk::BufferUsageFlags::TRANSFER_SRC)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let on_the_card = vk::MemoryPropertyFlags::DEVICE_LOCAL;
        let writable =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        unsafe {
            picture.image = device.create_image(&image_info, None)?;
            let needs = device.get_image_memory_requirements(picture.image);
            picture.memory = self.allocate(device, needs, on_the_card)?;
            device.bind_image_memory(picture.image, picture.memory, 0)?;
            picture.view = create_view(device, picture.image)?;
            picture.staging = device.create_buffer(&buffer_info, None)?;
            let needs = device.get_buffer_memory_requirements(picture.staging);
            picture.staging_memory = self.allocate(device, needs, writable)?;
            device.bind_buffer_memory(picture.staging, picture.staging_memory, 0)?;
        }
        Ok(())
    }

    fn allocate(
        &self,
        device: &ash::Device,
        needs: vk::MemoryRequirements,
        wanted: vk::MemoryPropertyFlags,
    ) -> Result<vk::DeviceMemory, CompositorError> {
        let Some(memory_type) = memory_type_in(&self.memory_types, needs, wanted) else {
            return Err(CompositorError::NoGraphicsCard);
        };
        let info = vk::MemoryAllocateInfo::default()
            .allocation_size(needs.size)
            .memory_type_index(memory_type);
        Ok(unsafe { device.allocate_memory(&info, None) }?)
    }

    /// The commands must be recording and outside a render pass.
    pub unsafe fn copy_new_picture(&mut self, device: &ash::Device, commands: vk::CommandBuffer) {
        let Some(picture) = &self.picture else {
            return;
        };
        if !self.picture_waits_to_be_copied {
            return;
        }
        self.picture_waits_to_be_copied = false;
        let written_to = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
        let read_by_the_shader = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        let before = picture_change(picture.image, vk::ImageLayout::UNDEFINED, written_to)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
        let after = picture_change(picture.image, written_to, read_by_the_shader)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        let whole = vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_extent(vk::Extent3D {
                width: picture.width,
                height: picture.height,
                depth: 1,
            });
        let any_stage = vk::PipelineStageFlags::ALL_COMMANDS;
        let no_flags = vk::DependencyFlags::empty();
        unsafe {
            device.cmd_pipeline_barrier(
                commands,
                any_stage,
                any_stage,
                no_flags,
                &[],
                &[],
                &[before],
            );
            device.cmd_copy_buffer_to_image(
                commands,
                picture.staging,
                picture.image,
                written_to,
                &[whole],
            );
            device.cmd_pipeline_barrier(
                commands,
                any_stage,
                any_stage,
                no_flags,
                &[],
                &[],
                &[after],
            );
        }
    }

    /// The commands must be recording, outside a render pass, with the frame ready to be copied
    /// into. `copy_new_picture` must have run since the last `set_picture`.
    pub unsafe fn draw(
        &self,
        device: &ash::Device,
        commands: vk::CommandBuffer,
        eyes: &[(Area, &[OverlayQuad])],
    ) {
        let whole_frame = vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent: vk::Extent2D {
                width: self.width,
                height: self.height,
            },
        };
        let begin = vk::RenderPassBeginInfo::default()
            .render_pass(self.render_pass)
            .framebuffer(self.framebuffer)
            .render_area(whole_frame);
        let graphics = vk::PipelineBindPoint::GRAPHICS;
        let both_shaders = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        unsafe {
            device.cmd_begin_render_pass(commands, &begin, vk::SubpassContents::INLINE);
            device.cmd_bind_pipeline(commands, graphics, self.pipeline);
            let sets = [self.set];
            device.cmd_bind_descriptor_sets(
                commands,
                graphics,
                self.pipeline_layout,
                0,
                &sets,
                &[],
            );
            for (area, quads) in eyes {
                device.cmd_set_viewport(commands, 0, &[viewport(*area)]);
                device.cmd_set_scissor(commands, 0, &[scissor(*area)]);
                for quad in *quads {
                    let bytes = quad_bytes(quad);
                    device.cmd_push_constants(
                        commands,
                        self.pipeline_layout,
                        both_shaders,
                        0,
                        &bytes,
                    );
                    device.cmd_draw(commands, CORNERS_DRAWN, 1, 0, 0);
                }
            }
            device.cmd_end_render_pass(commands);
        }
    }

    pub fn destroy(&mut self, device: &ash::Device) {
        if let Some(picture) = self.picture.take() {
            destroy_picture(device, &picture);
        }
        unsafe {
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
            device.destroy_sampler(self.sampler, None);
            device.destroy_framebuffer(self.framebuffer, None);
            device.destroy_image_view(self.frame_view, None);
            device.destroy_render_pass(self.render_pass, None);
        }
    }
}

fn destroy_picture(device: &ash::Device, picture: &Picture) {
    unsafe {
        device.destroy_image_view(picture.view, None);
        device.destroy_image(picture.image, None);
        device.free_memory(picture.memory, None);
        device.destroy_buffer(picture.staging, None);
        device.free_memory(picture.staging_memory, None);
    }
}

fn create_view(device: &ash::Device, image: vk::Image) -> Result<vk::ImageView, CompositorError> {
    let info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(FORMAT)
        .subresource_range(WHOLE_PICTURE);
    Ok(unsafe { device.create_image_view(&info, None) }?)
}

fn create_shader(device: &ash::Device, bytes: &[u8]) -> Result<vk::ShaderModule, CompositorError> {
    let words = shader_words(bytes);
    let info = vk::ShaderModuleCreateInfo::default().code(&words);
    Ok(unsafe { device.create_shader_module(&info, None) }?)
}

fn shader_words(bytes: &[u8]) -> Vec<u32> {
    let mut words = Vec::new();
    for word in bytes.as_chunks::<4>().0 {
        words.push(u32::from_le_bytes(*word));
    }
    words
}

fn picture_change(
    image: vk::Image,
    from: vk::ImageLayout,
    to: vk::ImageLayout,
) -> vk::ImageMemoryBarrier<'static> {
    vk::ImageMemoryBarrier::default()
        .old_layout(from)
        .new_layout(to)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(WHOLE_PICTURE)
}

fn viewport(area: Area) -> vk::Viewport {
    vk::Viewport {
        x: area.x as f32,
        y: area.y as f32,
        width: area.width as f32,
        height: area.height as f32,
        min_depth: 0.0,
        max_depth: 1.0,
    }
}

fn scissor(area: Area) -> vk::Rect2D {
    vk::Rect2D {
        offset: vk::Offset2D {
            x: area.x as i32,
            y: area.y as i32,
        },
        extent: vk::Extent2D {
            width: area.width,
            height: area.height,
        },
    }
}

fn quad_bytes(quad: &OverlayQuad) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(QUAD_BYTES as usize);
    let numbers = quad
        .picture_from_quad
        .iter()
        .chain(&quad.dot)
        .chain(&quad.color);
    for number in numbers {
        bytes.extend_from_slice(&number.to_ne_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shaders_are_whole_words_and_start_with_the_spirv_number() {
        for shader in [VERTEX_SHADER, FRAGMENT_SHADER] {
            assert_eq!(shader.len() % 4, 0);
            assert_eq!(shader_words(shader)[0], 0x0723_0203);
        }
    }

    #[test]
    fn a_quad_becomes_the_bytes_the_shaders_expect() {
        let mut quad = OverlayQuad {
            picture_from_quad: [0.0; 16],
            dot: [0.0; 4],
            color: [0.0; 4],
        };
        quad.picture_from_quad[0] = 1.0;
        quad.dot[0] = 2.0;
        quad.color[3] = 3.0;

        let bytes = quad_bytes(&quad);

        assert_eq!(bytes.len(), QUAD_BYTES as usize);
        assert_eq!(bytes[0..4], 1.0f32.to_ne_bytes());
        assert_eq!(bytes[64..68], 2.0f32.to_ne_bytes());
        assert_eq!(bytes[92..96], 3.0f32.to_ne_bytes());
    }
}
