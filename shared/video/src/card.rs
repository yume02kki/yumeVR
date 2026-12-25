//! Every Vulkan object here is created on the card's own device and destroyed with it.

use crate::VideoError;
use ash::vk;

const WAIT_NANOS: u64 = 2_000_000_000;

impl From<vk::Result> for VideoError {
    fn from(error: vk::Result) -> VideoError {
        VideoError::Card(format!("{error:?}"))
    }
}

pub(crate) struct Card {
    pub instance: ash::Instance,
    pub device: ash::Device,
    pub physical_device: vk::PhysicalDevice,
    pub video_instance: ash::khr::video_queue::Instance,
    pub video: ash::khr::video_queue::Device,
    pub video_encode: ash::khr::video_encode_queue::Device,
    pub work_family: u32,
    pub work_queue: vk::Queue,
    pub work_commands: vk::CommandBuffer,
    pub encode_family: u32,
    pub encode_queue: vk::Queue,
    pub encode_commands: vk::CommandBuffer,
    work_pool: vk::CommandPool,
    encode_pool: vk::CommandPool,
    fence: vk::Fence,
}

struct Choice {
    physical_device: vk::PhysicalDevice,
    work_family: u32,
    encode_family: u32,
}

impl Card {
    pub fn open(wanted_card: Option<[u8; 16]>) -> Result<Card, VideoError> {
        let entry = ash::Entry::linked();
        let application = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_3);
        let instance_info = vk::InstanceCreateInfo::default().application_info(&application);
        let instance = unsafe { entry.create_instance(&instance_info, None) }?;
        let choice = match choose(&instance, wanted_card) {
            Ok(choice) => choice,
            Err(error) => {
                unsafe { instance.destroy_instance(None) };
                return Err(error);
            }
        };
        let device = match create_device(&instance, &choice) {
            Ok(device) => device,
            Err(error) => {
                unsafe { instance.destroy_instance(None) };
                return Err(error);
            }
        };
        let mut card = Card {
            video_instance: ash::khr::video_queue::Instance::new(&entry, &instance),
            video: ash::khr::video_queue::Device::new(&instance, &device),
            video_encode: ash::khr::video_encode_queue::Device::new(&instance, &device),
            work_queue: unsafe { device.get_device_queue(choice.work_family, 0) },
            encode_queue: unsafe { device.get_device_queue(choice.encode_family, 0) },
            instance,
            device,
            physical_device: choice.physical_device,
            work_family: choice.work_family,
            encode_family: choice.encode_family,
            work_commands: vk::CommandBuffer::null(),
            encode_commands: vk::CommandBuffer::null(),
            work_pool: vk::CommandPool::null(),
            encode_pool: vk::CommandPool::null(),
            fence: vk::Fence::null(),
        };
        card.create_commands()?;
        Ok(card)
    }

    pub fn allocate(
        &self,
        needs: vk::MemoryRequirements,
        wanted: vk::MemoryPropertyFlags,
    ) -> Result<vk::DeviceMemory, VideoError> {
        let memory = unsafe {
            self.instance
                .get_physical_device_memory_properties(self.physical_device)
        };
        for index in 0..memory.memory_type_count {
            let is_allowed = needs.memory_type_bits & (1 << index) != 0;
            let flags = memory.memory_types[index as usize].property_flags;
            if is_allowed && flags.contains(wanted) {
                let memory_info = vk::MemoryAllocateInfo::default()
                    .allocation_size(needs.size)
                    .memory_type_index(index);
                return Ok(unsafe { self.device.allocate_memory(&memory_info, None) }?);
            }
        }
        Err(VideoError::Card(String::from(
            "no memory of the right kind",
        )))
    }

    pub fn run_and_wait(
        &self,
        queue: vk::Queue,
        commands: vk::CommandBuffer,
    ) -> Result<(), VideoError> {
        let command_list = [commands];
        let submit = vk::SubmitInfo::default().command_buffers(&command_list);
        unsafe {
            self.device.reset_fences(&[self.fence])?;
            self.device.queue_submit(queue, &[submit], self.fence)?;
            self.device
                .wait_for_fences(&[self.fence], true, WAIT_NANOS)?;
        }
        Ok(())
    }

    fn create_commands(&mut self) -> Result<(), VideoError> {
        unsafe {
            self.fence = self
                .device
                .create_fence(&vk::FenceCreateInfo::default(), None)?;
            self.work_pool = self.create_pool(self.work_family)?;
            self.work_commands = self.create_command_buffer(self.work_pool)?;
            self.encode_pool = self.create_pool(self.encode_family)?;
            self.encode_commands = self.create_command_buffer(self.encode_pool)?;
        }
        Ok(())
    }

    unsafe fn create_pool(&self, family: u32) -> Result<vk::CommandPool, VideoError> {
        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(family)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        Ok(unsafe { self.device.create_command_pool(&pool_info, None) }?)
    }

    unsafe fn create_command_buffer(
        &self,
        pool: vk::CommandPool,
    ) -> Result<vk::CommandBuffer, VideoError> {
        let buffer_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        Ok(unsafe { self.device.allocate_command_buffers(&buffer_info) }?[0])
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_fence(self.fence, None);
            self.device.destroy_command_pool(self.work_pool, None);
            self.device.destroy_command_pool(self.encode_pool, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

fn choose(instance: &ash::Instance, wanted_card: Option<[u8; 16]>) -> Result<Choice, VideoError> {
    let physical_devices = unsafe { instance.enumerate_physical_devices() }?;
    let mut why_not = String::from("there is no graphics card");
    for physical_device in physical_devices {
        if let Some(wanted) = wanted_card
            && card_id(instance, physical_device) != wanted
        {
            why_not = String::from("the picture is on a card that cannot encode");
            continue;
        }
        if !has_the_encoder(instance, physical_device)? {
            why_not = String::from("the card has no Vulkan H.264 encoder");
            continue;
        }
        let work_family = family_with(instance, physical_device, vk::QueueFlags::COMPUTE);
        let encode_family =
            family_with(instance, physical_device, vk::QueueFlags::VIDEO_ENCODE_KHR);
        if let (Some(work_family), Some(encode_family)) = (work_family, encode_family) {
            return Ok(Choice {
                physical_device,
                work_family,
                encode_family,
            });
        }
        why_not = String::from("the card has no queue for encoding");
    }
    Err(VideoError::NoCardEncoder(why_not))
}

fn card_id(instance: &ash::Instance, physical_device: vk::PhysicalDevice) -> [u8; 16] {
    let mut id = vk::PhysicalDeviceIDProperties::default();
    let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
    unsafe { instance.get_physical_device_properties2(physical_device, &mut properties) };
    id.device_uuid
}

fn has_the_encoder(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
) -> Result<bool, VideoError> {
    let offered = unsafe { instance.enumerate_device_extension_properties(physical_device) }?;
    for extension in &offered {
        if extension.extension_name_as_c_str() == Ok(ash::khr::video_encode_h264::NAME) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn family_with(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    wanted: vk::QueueFlags,
) -> Option<u32> {
    let families = unsafe { instance.get_physical_device_queue_family_properties(physical_device) };
    let found = families
        .iter()
        .position(|family| family.queue_flags.contains(wanted));
    found.map(|index| index as u32)
}

fn create_device(instance: &ash::Instance, choice: &Choice) -> Result<ash::Device, VideoError> {
    let priorities = [1.0];
    let mut families = vec![choice.work_family];
    if choice.encode_family != choice.work_family {
        families.push(choice.encode_family);
    }
    let mut queue_infos = Vec::new();
    for family in families {
        let queue_info = vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&priorities);
        queue_infos.push(queue_info);
    }
    let extensions = [
        ash::khr::video_queue::NAME.as_ptr(),
        ash::khr::video_encode_queue::NAME.as_ptr(),
        ash::khr::video_encode_h264::NAME.as_ptr(),
        ash::khr::external_memory_fd::NAME.as_ptr(),
    ];
    let basic = vk::PhysicalDeviceFeatures::default().shader_storage_image_extended_formats(true);
    let mut newer = vk::PhysicalDeviceVulkan13Features::default().synchronization2(true);
    let mut features = vk::PhysicalDeviceFeatures2::default()
        .features(basic)
        .push_next(&mut newer);
    let device_info = vk::DeviceCreateInfo::default()
        .queue_create_infos(&queue_infos)
        .enabled_extension_names(&extensions)
        .push_next(&mut features);
    Ok(unsafe { instance.create_device(choice.physical_device, &device_info, None) }?)
}
