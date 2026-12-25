//! The Vulkan handles here come from the game through `XrGraphicsBindingVulkanKHR`. OpenXR
//! promises they are valid until the session is destroyed, and a `Graphics` lives no longer than
//! its session. Everything it creates on the game's device it also destroys.

use crate::swapchains::{IMAGE_COUNT, SwapchainRequest};
use ash::vk;
use ash::vk::Handle;
use openxr_sys as xr;
use std::os::fd::{FromRawFd, OwnedFd};

pub struct Graphics {
    instance: ash::Instance,
    device: ash::Device,
    memory_exporter: ash::khr::external_memory_fd::Device,
    physical_device: vk::PhysicalDevice,
    queue: vk::Queue,
    queue_family: u32,
    command_pool: vk::CommandPool,
    swapchains: Vec<SwapchainImages>,
}

struct SwapchainImages {
    handle: u64,
    images: Vec<vk::Image>,
    memories: Vec<vk::DeviceMemory>,
    memory_size: u64,
    memory_type: u32,
}

pub struct SharedImages {
    pub memory_size: u64,
    pub memory_type: u32,
    pub files: Vec<OwnedFd>,
}

struct Holder {
    layout: vk::ImageLayout,
    queue_family: u32,
    access: vk::AccessFlags,
    stage: vk::PipelineStageFlags,
}

const NOT_USED_YET: Holder = Holder {
    layout: vk::ImageLayout::UNDEFINED,
    queue_family: vk::QUEUE_FAMILY_IGNORED,
    access: vk::AccessFlags::empty(),
    stage: vk::PipelineStageFlags::TOP_OF_PIPE,
};

const THE_SERVER: Holder = Holder {
    layout: vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
    queue_family: vk::QUEUE_FAMILY_EXTERNAL,
    access: vk::AccessFlags::empty(),
    stage: vk::PipelineStageFlags::TOP_OF_PIPE,
};

impl Graphics {
    pub fn from_binding(binding: &xr::GraphicsBindingVulkanKHR) -> Result<Graphics, vk::Result> {
        if binding.instance.is_null() || binding.physical_device.is_null() {
            return Err(vk::Result::ERROR_INITIALIZATION_FAILED);
        }
        if binding.device.is_null() {
            return Err(vk::Result::ERROR_INITIALIZATION_FAILED);
        }
        let entry = ash::Entry::linked();
        let instance_handle = vk::Instance::from_raw(binding.instance as u64);
        let device_handle = vk::Device::from_raw(binding.device as u64);
        let instance = unsafe { ash::Instance::load(entry.static_fn(), instance_handle) };
        let device = unsafe { ash::Device::load(instance.fp_v1_0(), device_handle) };
        let queue =
            unsafe { device.get_device_queue(binding.queue_family_index, binding.queue_index) };
        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(binding.queue_family_index)
            .flags(vk::CommandPoolCreateFlags::TRANSIENT);
        let command_pool = unsafe { device.create_command_pool(&pool_info, None) }?;
        let memory_exporter = ash::khr::external_memory_fd::Device::new(&instance, &device);
        Ok(Graphics {
            instance,
            device,
            memory_exporter,
            physical_device: vk::PhysicalDevice::from_raw(binding.physical_device as u64),
            queue,
            queue_family: binding.queue_family_index,
            command_pool,
            swapchains: Vec::new(),
        })
    }

    pub fn create_images(
        &mut self,
        handle: u64,
        request: &SwapchainRequest,
    ) -> Result<SharedImages, vk::Result> {
        let mut made = SwapchainImages {
            handle,
            images: Vec::new(),
            memories: Vec::new(),
            memory_size: 0,
            memory_type: 0,
        };
        let filled = self.fill(&mut made, request);
        let files = match filled {
            Ok(()) => self.export(&made),
            Err(error) => Err(error),
        };
        match files {
            Ok(files) => {
                let shared = SharedImages {
                    memory_size: made.memory_size,
                    memory_type: made.memory_type,
                    files,
                };
                self.swapchains.push(made);
                Ok(shared)
            }
            Err(error) => {
                self.destroy(&made);
                Err(error)
            }
        }
    }

    pub fn take_for_drawing(&self, handle: u64, image: u32) -> Result<(), vk::Result> {
        let image = self.image(handle, image)?;
        self.hand_over(&[image], &THE_SERVER, &self.the_game())
    }

    pub fn give_to_the_server(&self, handle: u64, image: u32) -> Result<(), vk::Result> {
        let image = self.image(handle, image)?;
        self.hand_over(&[image], &self.the_game(), &THE_SERVER)
    }

    fn the_game(&self) -> Holder {
        Holder {
            layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            queue_family: self.queue_family,
            access: vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
            stage: vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
        }
    }

    fn image(&self, handle: u64, image: u32) -> Result<vk::Image, vk::Result> {
        let swapchain = self.swapchains.iter().find(|known| known.handle == handle);
        match swapchain {
            Some(swapchain) => match swapchain.images.get(image as usize) {
                Some(image) => Ok(*image),
                None => Err(vk::Result::ERROR_UNKNOWN),
            },
            None => Err(vk::Result::ERROR_UNKNOWN),
        }
    }

    fn export(&self, swapchain: &SwapchainImages) -> Result<Vec<OwnedFd>, vk::Result> {
        let mut files = Vec::new();
        for memory in &swapchain.memories {
            let export_info = vk::MemoryGetFdInfoKHR::default()
                .memory(*memory)
                .handle_type(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD);
            let file = unsafe { self.memory_exporter.get_memory_fd(&export_info) }?;
            files.push(unsafe { OwnedFd::from_raw_fd(file) });
        }
        Ok(files)
    }

    pub fn images_of(&self, handle: u64) -> Option<Vec<u64>> {
        let swapchain = self
            .swapchains
            .iter()
            .find(|known| known.handle == handle)?;
        let mut raw_images = Vec::new();
        for image in &swapchain.images {
            raw_images.push(image.as_raw());
        }
        Some(raw_images)
    }

    pub fn destroy_images(&mut self, handle: u64) {
        let found = self
            .swapchains
            .iter()
            .position(|known| known.handle == handle);
        if let Some(index) = found {
            let swapchain = self.swapchains.remove(index);
            self.destroy(&swapchain);
        }
    }

    fn fill(
        &self,
        swapchain: &mut SwapchainImages,
        request: &SwapchainRequest,
    ) -> Result<(), vk::Result> {
        for _ in 0..IMAGE_COUNT {
            let image = self.create_image(request)?;
            swapchain.images.push(image);
            let needs = unsafe { self.device.get_image_memory_requirements(image) };
            let Some(memory_type) = self.graphics_card_memory_type(needs.memory_type_bits) else {
                return Err(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
            };
            swapchain.memory_size = needs.size;
            swapchain.memory_type = memory_type;
            let memory = self.allocate_memory_for(image, needs.size, memory_type)?;
            swapchain.memories.push(memory);
            unsafe { self.device.bind_image_memory(image, memory, 0) }?;
        }
        let server = Holder {
            queue_family: vk::QUEUE_FAMILY_IGNORED,
            ..THE_SERVER
        };
        self.hand_over(&swapchain.images, &NOT_USED_YET, &server)
    }

    fn create_image(&self, request: &SwapchainRequest) -> Result<vk::Image, vk::Result> {
        let size = vk::Extent3D {
            width: request.width,
            height: request.height,
            depth: 1,
        };
        let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT
            | vk::ImageUsageFlags::SAMPLED
            | vk::ImageUsageFlags::TRANSFER_SRC
            | vk::ImageUsageFlags::TRANSFER_DST;
        let mut shared_info = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD);
        let image_info = vk::ImageCreateInfo::default()
            .push_next(&mut shared_info)
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::from_raw(request.format as i32))
            .extent(size)
            .mip_levels(1)
            .array_layers(request.array_size)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        unsafe { self.device.create_image(&image_info, None) }
    }

    fn allocate_memory_for(
        &self,
        image: vk::Image,
        size: u64,
        memory_type: u32,
    ) -> Result<vk::DeviceMemory, vk::Result> {
        let mut export_info = vk::ExportMemoryAllocateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD);
        let mut only_for_this_image = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let memory_info = vk::MemoryAllocateInfo::default()
            .push_next(&mut export_info)
            .push_next(&mut only_for_this_image)
            .allocation_size(size)
            .memory_type_index(memory_type);
        unsafe { self.device.allocate_memory(&memory_info, None) }
    }

    fn graphics_card_memory_type(&self, allowed_types: u32) -> Option<u32> {
        let memory = unsafe {
            self.instance
                .get_physical_device_memory_properties(self.physical_device)
        };
        for index in 0..memory.memory_type_count {
            let is_allowed = allowed_types & (1 << index) != 0;
            let flags = memory.memory_types[index as usize].property_flags;
            if is_allowed && flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL) {
                return Some(index);
            }
        }
        None
    }

    fn hand_over(
        &self,
        images: &[vk::Image],
        from: &Holder,
        to: &Holder,
    ) -> Result<(), vk::Result> {
        let buffer_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let buffers = unsafe { self.device.allocate_command_buffers(&buffer_info) }?;
        let outcome = self.record_and_run(buffers[0], images, from, to);
        unsafe {
            self.device
                .free_command_buffers(self.command_pool, &buffers)
        };
        outcome
    }

    fn record_and_run(
        &self,
        commands: vk::CommandBuffer,
        images: &[vk::Image],
        from: &Holder,
        to: &Holder,
    ) -> Result<(), vk::Result> {
        let whole_image = vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: vk::REMAINING_ARRAY_LAYERS,
        };
        let mut changes = Vec::new();
        for image in images {
            let change = vk::ImageMemoryBarrier::default()
                .old_layout(from.layout)
                .new_layout(to.layout)
                .src_queue_family_index(from.queue_family)
                .dst_queue_family_index(to.queue_family)
                .src_access_mask(from.access)
                .dst_access_mask(to.access)
                .image(*image)
                .subresource_range(whole_image);
            changes.push(change);
        }
        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        let command_list = [commands];
        let submit = vk::SubmitInfo::default().command_buffers(&command_list);
        unsafe {
            self.device.begin_command_buffer(commands, &begin_info)?;
            self.device.cmd_pipeline_barrier(
                commands,
                from.stage,
                to.stage,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &changes,
            );
            self.device.end_command_buffer(commands)?;
            self.device
                .queue_submit(self.queue, &[submit], vk::Fence::null())?;
            self.device.queue_wait_idle(self.queue)
        }
    }

    fn destroy(&self, swapchain: &SwapchainImages) {
        unsafe {
            for image in &swapchain.images {
                self.device.destroy_image(*image, None);
            }
            for memory in &swapchain.memories {
                self.device.free_memory(*memory, None);
            }
        }
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        for swapchain in &self.swapchains {
            self.destroy(swapchain);
        }
        unsafe {
            self.device.destroy_command_pool(self.command_pool, None);
        }
    }
}
