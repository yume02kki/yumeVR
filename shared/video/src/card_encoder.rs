//! Every Vulkan object here is created on the encoder's own device and destroyed by it. A shared
//! picture must be image memory exported by the same graphics card, created as README.md says. A
//! wrong descriptor is refused by Vulkan, not used.

use crate::card::Card;
use crate::h264_numbers::{
    CodedSize, FrameCounter, FrameNumbers, LOG2_MOST_FRAME_NUMBERS_MINUS_4,
    LOG2_MOST_PICTURE_ORDERS_MINUS_4, level_for,
};
use crate::{EncodedFrame, EncoderSettings, Picture, VideoError};
use ash::vk;
use ash::vk::native as h264;
use std::os::fd::{AsRawFd, IntoRawFd, OwnedFd};
use std::ptr;

const RGBA_SRGB: u32 = 43;
const BITSTREAM_BYTES: u64 = 8 * 1024 * 1024;
const REFERENCE_PICTURES: usize = 2;
const QUALITY_WITHOUT_RATE_CONTROL: i32 = 26;
const VIRTUAL_BUFFER_MILLIS: u32 = 200;
const NO_REFERENCE: u8 = 0xFF;
const SRGB_PRIMARIES: u8 = 1;
const SRGB_CURVE: u8 = 13;
const BT601_MATRIX: u8 = 6;
const CONVERTER: &[u8] = include_bytes!("../shaders/rgb_to_yuv.spv");
const CONVERTER_BLOCK: u32 = 16;
const ALL_COMMANDS: vk::PipelineStageFlags = vk::PipelineStageFlags::ALL_COMMANDS;

pub struct CardPicture {
    pub width: u32,
    pub height: u32,
    pub vulkan_format: u32,
    pub memory_size: u64,
    pub memory_type: u32,
    pub card: [u8; 16],
    pub file: OwnedFd,
}

#[derive(Default)]
struct Owned {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
}

#[derive(Default)]
struct Limits {
    header_version: vk::ExtensionProperties,
    rate_control: vk::VideoEncodeRateControlModeFlagsKHR,
    bitstream_size_step: u64,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Feedback {
    offset: u32,
    bytes: u32,
    status: i32,
}

pub struct CardEncoder {
    card: Card,
    settings: EncoderSettings,
    size: CodedSize,
    limits: Limits,
    counter: FrameCounter,
    previous: Option<FrameNumbers>,
    frames_encoded: u64,
    headers: Vec<u8>,
    source_is_shared: bool,
    source: Owned,
    upload: vk::Buffer,
    upload_memory: vk::DeviceMemory,
    brightness: Owned,
    colour: Owned,
    input: Owned,
    references: Owned,
    reference_views: [vk::ImageView; REFERENCE_PICTURES],
    bitstream: vk::Buffer,
    bitstream_memory: vk::DeviceMemory,
    bitstream_size: u64,
    session: vk::VideoSessionKHR,
    session_memories: Vec<vk::DeviceMemory>,
    parameters: vk::VideoSessionParametersKHR,
    query_pool: vk::QueryPool,
    shader: vk::ShaderModule,
    set_layout: vk::DescriptorSetLayout,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    descriptor_pool: vk::DescriptorPool,
    descriptors: vk::DescriptorSet,
}

impl CardEncoder {
    pub fn for_pictures(
        settings: EncoderSettings,
        width: u32,
        height: u32,
    ) -> Result<CardEncoder, VideoError> {
        let mut encoder = CardEncoder::open(settings, width, height, None)?;
        encoder.create_own_source()?;
        encoder.create_everything_else()?;
        Ok(encoder)
    }

    pub fn for_card_picture(
        settings: EncoderSettings,
        picture: CardPicture,
    ) -> Result<CardEncoder, VideoError> {
        if picture.vulkan_format != RGBA_SRGB {
            return Err(VideoError::BadPictureSize);
        }
        let card = Some(picture.card);
        let mut encoder = CardEncoder::open(settings, picture.width, picture.height, card)?;
        encoder.import_source(picture)?;
        encoder.create_everything_else()?;
        Ok(encoder)
    }

    pub fn request_keyframe(&mut self) {
        self.counter.request_keyframe();
    }

    pub fn encode(&mut self, picture: &Picture) -> Result<EncodedFrame, VideoError> {
        let same_size = picture.width() as u32 == self.size.width
            && picture.height() as u32 == self.size.height;
        if self.source_is_shared || !same_size {
            return Err(VideoError::BadPictureSize);
        }
        self.fill_upload(picture)?;
        self.encode_source()
    }

    pub fn encode_card_picture(&mut self) -> Result<EncodedFrame, VideoError> {
        if !self.source_is_shared {
            return Err(VideoError::BadPictureSize);
        }
        self.encode_source()
    }

    fn open(
        settings: EncoderSettings,
        width: u32,
        height: u32,
        wanted_card: Option<[u8; 16]>,
    ) -> Result<CardEncoder, VideoError> {
        let Some(size) = CodedSize::for_picture(width, height) else {
            return Err(VideoError::BadPictureSize);
        };
        let card = Card::open(wanted_card)?;
        let limits = limits_of(&card, size)?;
        Ok(CardEncoder {
            card,
            settings,
            size,
            limits,
            counter: FrameCounter::new(settings.frames_between_keyframes),
            previous: None,
            frames_encoded: 0,
            headers: Vec::new(),
            source_is_shared: false,
            source: Owned::default(),
            upload: vk::Buffer::null(),
            upload_memory: vk::DeviceMemory::null(),
            brightness: Owned::default(),
            colour: Owned::default(),
            input: Owned::default(),
            references: Owned::default(),
            reference_views: [vk::ImageView::null(); REFERENCE_PICTURES],
            bitstream: vk::Buffer::null(),
            bitstream_memory: vk::DeviceMemory::null(),
            bitstream_size: 0,
            session: vk::VideoSessionKHR::null(),
            session_memories: Vec::new(),
            parameters: vk::VideoSessionParametersKHR::null(),
            query_pool: vk::QueryPool::null(),
            shader: vk::ShaderModule::null(),
            set_layout: vk::DescriptorSetLayout::null(),
            pipeline_layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
            descriptor_pool: vk::DescriptorPool::null(),
            descriptors: vk::DescriptorSet::null(),
        })
    }

    fn create_everything_else(&mut self) -> Result<(), VideoError> {
        self.create_converter_pictures()?;
        self.create_encoder_pictures()?;
        self.create_bitstream()?;
        self.create_session()?;
        self.create_parameters()?;
        self.create_query_pool()?;
        self.create_converter()
    }

    fn encode_source(&mut self) -> Result<EncodedFrame, VideoError> {
        let numbers = self.counter.next_frame();
        self.record_conversion()?;
        self.card
            .run_and_wait(self.card.work_queue, self.card.work_commands)?;
        self.record_encoding(numbers)?;
        self.card
            .run_and_wait(self.card.encode_queue, self.card.encode_commands)?;
        let mut h264 = Vec::new();
        if numbers.is_keyframe {
            h264.extend_from_slice(&self.headers);
        }
        self.read_bitstream(&mut h264)?;
        self.previous = Some(numbers);
        self.frames_encoded += 1;
        Ok(EncodedFrame {
            h264,
            is_keyframe: numbers.is_keyframe,
        })
    }

    fn coded_extent(&self) -> vk::Extent2D {
        vk::Extent2D {
            width: self.size.coded_width,
            height: self.size.coded_height,
        }
    }

    fn create_own_source(&mut self) -> Result<(), VideoError> {
        let image_info = source_info(self.size.width, self.size.height);
        fill(
            &self.card,
            &mut self.source,
            &image_info,
            vk::Format::R8G8B8A8_UNORM,
        )?;
        let buffer_info = vk::BufferCreateInfo::default()
            .size(self.upload_size())
            .usage(vk::BufferUsageFlags::TRANSFER_SRC)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let writable =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        unsafe {
            let device = &self.card.device;
            self.upload = device.create_buffer(&buffer_info, None)?;
            let needs = device.get_buffer_memory_requirements(self.upload);
            self.upload_memory = self.card.allocate(needs, writable)?;
            device.bind_buffer_memory(self.upload, self.upload_memory, 0)?;
        }
        Ok(())
    }

    fn import_source(&mut self, picture: CardPicture) -> Result<(), VideoError> {
        self.source_is_shared = true;
        let mut shared_info = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD);
        let image_info = source_info(picture.width, picture.height).push_next(&mut shared_info);
        let device = &self.card.device;
        unsafe {
            self.source.image = device.create_image(&image_info, None)?;
            let mut import_info = vk::ImportMemoryFdInfoKHR::default()
                .handle_type(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD)
                .fd(picture.file.as_raw_fd());
            let mut only_for_this_image =
                vk::MemoryDedicatedAllocateInfo::default().image(self.source.image);
            let memory_info = vk::MemoryAllocateInfo::default()
                .push_next(&mut import_info)
                .push_next(&mut only_for_this_image)
                .allocation_size(picture.memory_size)
                .memory_type_index(picture.memory_type);
            self.source.memory = device.allocate_memory(&memory_info, None)?;
            let _now_owned_by_vulkan = picture.file.into_raw_fd();
            device.bind_image_memory(self.source.image, self.source.memory, 0)?;
            let view_info = view_info(self.source.image, vk::Format::R8G8B8A8_UNORM, 0);
            self.source.view = device.create_image_view(&view_info, None)?;
        }
        Ok(())
    }

    fn upload_size(&self) -> u64 {
        self.size.width as u64 * self.size.height as u64 * 4
    }

    fn fill_upload(&self, picture: &Picture) -> Result<(), VideoError> {
        let size = self.upload_size();
        let flags = vk::MemoryMapFlags::empty();
        let device = &self.card.device;
        unsafe {
            let start = device.map_memory(self.upload_memory, 0, size, flags)?;
            let rgba = std::slice::from_raw_parts_mut(start.cast::<u8>(), size as usize);
            let mut read = 0;
            let mut written = 0;
            let rgb = picture.rgb();
            while read < rgb.len() {
                rgba[written..written + 3].copy_from_slice(&rgb[read..read + 3]);
                rgba[written + 3] = 255;
                read += 3;
                written += 4;
            }
            device.unmap_memory(self.upload_memory);
        }
        Ok(())
    }

    fn create_converter_pictures(&mut self) -> Result<(), VideoError> {
        let usage = vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC;
        let whole = self.coded_extent();
        let half = vk::Extent2D {
            width: whole.width / 2,
            height: whole.height / 2,
        };
        let brightness_info = plain_image_info(whole, vk::Format::R8_UNORM, usage);
        let colour_info = plain_image_info(half, vk::Format::R8G8_UNORM, usage);
        fill(
            &self.card,
            &mut self.brightness,
            &brightness_info,
            vk::Format::R8_UNORM,
        )?;
        fill(
            &self.card,
            &mut self.colour,
            &colour_info,
            vk::Format::R8G8_UNORM,
        )
    }

    fn create_encoder_pictures(&mut self) -> Result<(), VideoError> {
        let mut h264_profile = h264_profile();
        let mut usage_hints = usage_hints();
        let profiles = [video_profile(&mut h264_profile, &mut usage_hints)];
        let input_usage =
            vk::ImageUsageFlags::VIDEO_ENCODE_SRC_KHR | vk::ImageUsageFlags::TRANSFER_DST;
        let reference_usage = vk::ImageUsageFlags::VIDEO_ENCODE_DPB_KHR;
        let input_format = self.format_for(input_usage, &profiles)?;
        let reference_format = self.format_for(reference_usage, &profiles)?;
        let families = [self.card.work_family, self.card.encode_family];
        let mut input_profiles = vk::VideoProfileListInfoKHR::default().profiles(&profiles);
        let mut input_info = plain_image_info(self.coded_extent(), input_format, input_usage)
            .push_next(&mut input_profiles);
        if self.card.work_family != self.card.encode_family {
            input_info = input_info
                .sharing_mode(vk::SharingMode::CONCURRENT)
                .queue_family_indices(&families);
        }
        fill(&self.card, &mut self.input, &input_info, input_format)?;
        let mut reference_profiles = vk::VideoProfileListInfoKHR::default().profiles(&profiles);
        let reference_info =
            plain_image_info(self.coded_extent(), reference_format, reference_usage)
                .array_layers(REFERENCE_PICTURES as u32)
                .push_next(&mut reference_profiles);
        fill(
            &self.card,
            &mut self.references,
            &reference_info,
            reference_format,
        )?;
        self.reference_views[0] = self.references.view;
        let second = view_info(self.references.image, reference_format, 1);
        self.reference_views[1] = unsafe { self.card.device.create_image_view(&second, None) }?;
        Ok(())
    }

    fn format_for(
        &self,
        usage: vk::ImageUsageFlags,
        profiles: &[vk::VideoProfileInfoKHR],
    ) -> Result<vk::Format, VideoError> {
        let mut profile_list = vk::VideoProfileListInfoKHR::default().profiles(profiles);
        let format_info = vk::PhysicalDeviceVideoFormatInfoKHR::default()
            .image_usage(usage)
            .push_next(&mut profile_list);
        let ask = self
            .card
            .video_instance
            .fp()
            .get_physical_device_video_format_properties_khr;
        let physical_device = self.card.physical_device;
        let mut count = 0;
        unsafe { ask(physical_device, &format_info, &mut count, ptr::null_mut()) }.result()?;
        let mut formats = vec![vk::VideoFormatPropertiesKHR::default(); count as usize];
        unsafe {
            ask(
                physical_device,
                &format_info,
                &mut count,
                formats.as_mut_ptr(),
            )
        }
        .result()?;
        for offered in &formats[..count as usize] {
            if offered.format == vk::Format::G8_B8R8_2PLANE_420_UNORM {
                return Ok(offered.format);
            }
        }
        Err(VideoError::NoCardEncoder(String::from(
            "the card's encoder does not take the picture format we make",
        )))
    }

    fn create_bitstream(&mut self) -> Result<(), VideoError> {
        let step = self.limits.bitstream_size_step.max(1);
        self.bitstream_size = BITSTREAM_BYTES.div_ceil(step) * step;
        let mut h264_profile = h264_profile();
        let mut usage_hints = usage_hints();
        let profiles = [video_profile(&mut h264_profile, &mut usage_hints)];
        let mut profile_list = vk::VideoProfileListInfoKHR::default().profiles(&profiles);
        let buffer_info = vk::BufferCreateInfo::default()
            .size(self.bitstream_size)
            .usage(vk::BufferUsageFlags::VIDEO_ENCODE_DST_KHR)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .push_next(&mut profile_list);
        let readable =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let fast_to_read = readable | vk::MemoryPropertyFlags::HOST_CACHED;
        unsafe {
            let device = &self.card.device;
            self.bitstream = device.create_buffer(&buffer_info, None)?;
            let needs = device.get_buffer_memory_requirements(self.bitstream);
            self.bitstream_memory = match self.card.allocate(needs, fast_to_read) {
                Ok(memory) => memory,
                Err(_) => self.card.allocate(needs, readable)?,
            };
            device.bind_buffer_memory(self.bitstream, self.bitstream_memory, 0)?;
        }
        Ok(())
    }

    fn create_session(&mut self) -> Result<(), VideoError> {
        let mut h264_profile = h264_profile();
        let mut usage_hints = usage_hints();
        let profile = video_profile(&mut h264_profile, &mut usage_hints);
        let session_info = vk::VideoSessionCreateInfoKHR::default()
            .queue_family_index(self.card.encode_family)
            .video_profile(&profile)
            .picture_format(vk::Format::G8_B8R8_2PLANE_420_UNORM)
            .max_coded_extent(self.coded_extent())
            .reference_picture_format(vk::Format::G8_B8R8_2PLANE_420_UNORM)
            .max_dpb_slots(REFERENCE_PICTURES as u32)
            .max_active_reference_pictures(1)
            .std_header_version(&self.limits.header_version);
        let device = self.card.device.handle();
        let video = self.card.video.fp();
        unsafe {
            (video.create_video_session_khr)(device, &session_info, ptr::null(), &mut self.session)
        }
        .result()?;
        let ask = video.get_video_session_memory_requirements_khr;
        let mut count = 0;
        unsafe { ask(device, self.session, &mut count, ptr::null_mut()) }.result()?;
        let mut needs = vec![vk::VideoSessionMemoryRequirementsKHR::default(); count as usize];
        unsafe { ask(device, self.session, &mut count, needs.as_mut_ptr()) }.result()?;
        let mut binds = Vec::new();
        for need in &needs[..count as usize] {
            let wanted = vk::MemoryPropertyFlags::empty();
            let memory = self.card.allocate(need.memory_requirements, wanted)?;
            self.session_memories.push(memory);
            let bind = vk::BindVideoSessionMemoryInfoKHR::default()
                .memory_bind_index(need.memory_bind_index)
                .memory(memory)
                .memory_offset(0)
                .memory_size(need.memory_requirements.size);
            binds.push(bind);
        }
        let bind = video.bind_video_session_memory_khr;
        unsafe { bind(device, self.session, binds.len() as u32, binds.as_ptr()) }.result()?;
        Ok(())
    }

    fn create_parameters(&mut self) -> Result<(), VideoError> {
        let colours = colour_description(self.settings.frames_per_second);
        let mut sequence = sequence_parameters(self.size);
        sequence.level_idc = level_for(self.size, self.settings.frames_per_second);
        sequence.pSequenceParameterSetVui = &colours;
        let sequences = [sequence];
        let pictures = [picture_parameters()];
        let to_add = vk::VideoEncodeH264SessionParametersAddInfoKHR::default()
            .std_sp_ss(&sequences)
            .std_pp_ss(&pictures);
        let mut h264_info = vk::VideoEncodeH264SessionParametersCreateInfoKHR::default()
            .max_std_sps_count(1)
            .max_std_pps_count(1)
            .parameters_add_info(&to_add);
        let parameters_info = vk::VideoSessionParametersCreateInfoKHR::default()
            .video_session(self.session)
            .push_next(&mut h264_info);
        let device = self.card.device.handle();
        let create = self.card.video.fp().create_video_session_parameters_khr;
        unsafe { create(device, &parameters_info, ptr::null(), &mut self.parameters) }.result()?;
        self.headers = self.encoded_headers()?;
        Ok(())
    }

    fn encoded_headers(&self) -> Result<Vec<u8>, VideoError> {
        let mut which = vk::VideoEncodeH264SessionParametersGetInfoKHR::default()
            .write_std_sps(true)
            .write_std_pps(true);
        let get_info = vk::VideoEncodeSessionParametersGetInfoKHR::default()
            .video_session_parameters(self.parameters)
            .push_next(&mut which);
        let device = self.card.device.handle();
        let get = self
            .card
            .video_encode
            .fp()
            .get_encoded_video_session_parameters_khr;
        let mut size = 0;
        unsafe {
            get(
                device,
                &get_info,
                ptr::null_mut(),
                &mut size,
                ptr::null_mut(),
            )
        }
        .result()?;
        let mut headers = vec![0u8; size];
        let start = headers.as_mut_ptr().cast();
        unsafe { get(device, &get_info, ptr::null_mut(), &mut size, start) }.result()?;
        headers.truncate(size);
        Ok(headers)
    }

    fn create_query_pool(&mut self) -> Result<(), VideoError> {
        let mut h264_profile = h264_profile();
        let mut usage_hints = usage_hints();
        let mut profile = video_profile(&mut h264_profile, &mut usage_hints);
        let mut wanted = vk::QueryPoolVideoEncodeFeedbackCreateInfoKHR::default()
            .encode_feedback_flags(
                vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BUFFER_OFFSET
                    | vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BYTES_WRITTEN,
            );
        let pool_info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::VIDEO_ENCODE_FEEDBACK_KHR)
            .query_count(1)
            .push_next(&mut wanted)
            .push_next(&mut profile);
        self.query_pool = unsafe { self.card.device.create_query_pool(&pool_info, None) }?;
        Ok(())
    }

    fn create_converter(&mut self) -> Result<(), VideoError> {
        let words = shader_words(CONVERTER);
        let shader_info = vk::ShaderModuleCreateInfo::default().code(&words);
        let bindings = [
            binding(0, vk::DescriptorType::SAMPLED_IMAGE),
            binding(1, vk::DescriptorType::STORAGE_IMAGE),
            binding(2, vk::DescriptorType::STORAGE_IMAGE),
        ];
        let set_layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        let pool_sizes = [
            pool_size(vk::DescriptorType::SAMPLED_IMAGE, 1),
            pool_size(vk::DescriptorType::STORAGE_IMAGE, 2),
        ];
        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(1)
            .pool_sizes(&pool_sizes);
        let device = &self.card.device;
        unsafe {
            self.shader = device.create_shader_module(&shader_info, None)?;
            self.set_layout = device.create_descriptor_set_layout(&set_layout_info, None)?;
            let set_layouts = [self.set_layout];
            let layout_info = vk::PipelineLayoutCreateInfo::default().set_layouts(&set_layouts);
            self.pipeline_layout = device.create_pipeline_layout(&layout_info, None)?;
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(self.shader)
                .name(c"main");
            let pipeline_info = vk::ComputePipelineCreateInfo::default()
                .stage(stage)
                .layout(self.pipeline_layout);
            let no_cache = vk::PipelineCache::null();
            let created = device.create_compute_pipelines(no_cache, &[pipeline_info], None);
            self.pipeline = match created {
                Ok(pipelines) => pipelines[0],
                Err((_, error)) => return Err(VideoError::from(error)),
            };
            self.descriptor_pool = device.create_descriptor_pool(&pool_info, None)?;
            let set_info = vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(self.descriptor_pool)
                .set_layouts(&set_layouts);
            self.descriptors = device.allocate_descriptor_sets(&set_info)?[0];
        }
        self.point_converter_at_pictures();
        Ok(())
    }

    fn point_converter_at_pictures(&self) {
        let read = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        let written = vk::ImageLayout::GENERAL;
        let source = [picture_binding(self.source.view, read)];
        let brightness = [picture_binding(self.brightness.view, written)];
        let colour = [picture_binding(self.colour.view, written)];
        let writes = [
            self.descriptor_write(0, vk::DescriptorType::SAMPLED_IMAGE, &source),
            self.descriptor_write(1, vk::DescriptorType::STORAGE_IMAGE, &brightness),
            self.descriptor_write(2, vk::DescriptorType::STORAGE_IMAGE, &colour),
        ];
        unsafe { self.card.device.update_descriptor_sets(&writes, &[]) };
    }

    fn descriptor_write<'a>(
        &self,
        binding: u32,
        kind: vk::DescriptorType,
        picture: &'a [vk::DescriptorImageInfo],
    ) -> vk::WriteDescriptorSet<'a> {
        vk::WriteDescriptorSet::default()
            .dst_set(self.descriptors)
            .dst_binding(binding)
            .descriptor_type(kind)
            .image_info(picture)
    }

    fn record_conversion(&self) -> Result<(), VideoError> {
        let device = &self.card.device;
        let commands = self.card.work_commands;
        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        let undefined = vk::ImageLayout::UNDEFINED;
        let general = vk::ImageLayout::GENERAL;
        let copy_from = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
        let copy_to = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
        let to_write = [
            layout_change(self.brightness.image, undefined, general),
            layout_change(self.colour.image, undefined, general),
            layout_change(self.input.image, undefined, copy_to),
        ];
        let to_copy = [
            layout_change(self.brightness.image, general, copy_from),
            layout_change(self.colour.image, general, copy_from),
        ];
        let whole = self.coded_extent();
        let groups_wide = whole.width.div_ceil(CONVERTER_BLOCK);
        let groups_high = whole.height.div_ceil(CONVERTER_BLOCK);
        let compute = vk::PipelineBindPoint::COMPUTE;
        unsafe {
            device.begin_command_buffer(commands, &begin_info)?;
            self.record_source_arrival();
            change(device, commands, &to_write);
            device.cmd_bind_pipeline(commands, compute, self.pipeline);
            device.cmd_bind_descriptor_sets(
                commands,
                compute,
                self.pipeline_layout,
                0,
                &[self.descriptors],
                &[],
            );
            device.cmd_dispatch(commands, groups_wide, groups_high, 1);
            change(device, commands, &to_copy);
            self.record_plane_copy(self.brightness.image, vk::ImageAspectFlags::PLANE_0, 1);
            self.record_plane_copy(self.colour.image, vk::ImageAspectFlags::PLANE_1, 2);
            self.record_source_return();
            device.end_command_buffer(commands)?;
        }
        Ok(())
    }

    unsafe fn record_source_arrival(&self) {
        let device = &self.card.device;
        let commands = self.card.work_commands;
        let read = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        let copy_from = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
        let copy_to = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
        let image = self.source.image;
        if self.source_is_shared {
            let take = layout_change(image, copy_from, read)
                .src_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                .dst_queue_family_index(self.card.work_family);
            unsafe { change(device, commands, &[take]) };
            return;
        }
        let whole_picture = vk::BufferImageCopy {
            buffer_offset: 0,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: one_layer(vk::ImageAspectFlags::COLOR),
            image_offset: vk::Offset3D::default(),
            image_extent: vk::Extent3D {
                width: self.size.width,
                height: self.size.height,
                depth: 1,
            },
        };
        unsafe {
            change(
                device,
                commands,
                &[layout_change(image, vk::ImageLayout::UNDEFINED, copy_to)],
            );
            device.cmd_copy_buffer_to_image(
                commands,
                self.upload,
                image,
                copy_to,
                &[whole_picture],
            );
            change(device, commands, &[layout_change(image, copy_to, read)]);
        }
    }

    unsafe fn record_source_return(&self) {
        if !self.source_is_shared {
            return;
        }
        let read = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        let copy_from = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
        let give_back = layout_change(self.source.image, read, copy_from)
            .src_queue_family_index(self.card.work_family)
            .dst_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL);
        unsafe { change(&self.card.device, self.card.work_commands, &[give_back]) };
    }

    unsafe fn record_plane_copy(&self, from: vk::Image, plane: vk::ImageAspectFlags, shrink: u32) {
        let whole = self.coded_extent();
        let region = vk::ImageCopy {
            src_subresource: one_layer(vk::ImageAspectFlags::COLOR),
            src_offset: vk::Offset3D::default(),
            dst_subresource: one_layer(plane),
            dst_offset: vk::Offset3D::default(),
            extent: vk::Extent3D {
                width: whole.width / shrink,
                height: whole.height / shrink,
                depth: 1,
            },
        };
        unsafe {
            self.card.device.cmd_copy_image(
                self.card.work_commands,
                from,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                self.input.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[region],
            );
        }
    }

    fn record_encoding(&self, numbers: FrameNumbers) -> Result<(), VideoError> {
        let device = &self.card.device;
        let commands = self.card.encode_commands;
        let video = self.card.video.fp();
        let is_first_frame = self.frames_encoded == 0;
        let new_slot_index = (self.frames_encoded % REFERENCE_PICTURES as u64) as usize;
        let old_slot_index = 1 - new_slot_index;
        let old_numbers = match (numbers.is_keyframe, self.previous) {
            (false, Some(previous)) => Some(previous),
            _ => None,
        };

        let source_picture = self.picture_resource(self.input.view);
        let new_picture = self.picture_resource(self.reference_views[new_slot_index]);
        let old_picture = self.picture_resource(self.reference_views[old_slot_index]);
        let new_reference = reference_info(numbers);
        let old_reference = reference_info(old_numbers.unwrap_or(numbers));
        let mut new_details =
            vk::VideoEncodeH264DpbSlotInfoKHR::default().std_reference_info(&new_reference);
        let mut old_details =
            vk::VideoEncodeH264DpbSlotInfoKHR::default().std_reference_info(&old_reference);
        let new_slot = vk::VideoReferenceSlotInfoKHR::default()
            .slot_index(new_slot_index as i32)
            .picture_resource(&new_picture)
            .push_next(&mut new_details);
        let old_slot = vk::VideoReferenceSlotInfoKHR::default()
            .slot_index(old_slot_index as i32)
            .picture_resource(&old_picture)
            .push_next(&mut old_details);
        let not_in_use_yet = vk::VideoReferenceSlotInfoKHR::default()
            .slot_index(-1)
            .picture_resource(&new_picture);
        let with_the_old_picture = [old_slot, not_in_use_yet];
        let (bound, referenced) = match old_numbers {
            Some(_) => (&with_the_old_picture[..], &with_the_old_picture[..1]),
            None => (&with_the_old_picture[1..], &with_the_old_picture[..0]),
        };

        let mode = self.rate_control_mode();
        let uses_rate_control = mode != vk::VideoEncodeRateControlModeFlagsKHR::DISABLED;
        let all_layers = [self.rate_control_layer()];
        let layers = if uses_rate_control {
            &all_layers[..]
        } else {
            &all_layers[..0]
        };
        let mut h264_rate_at_begin = h264_rate_control();
        let mut h264_rate_at_control = h264_rate_control();
        let mut rate_at_begin = rate_control(mode, layers);
        let mut rate_at_control = rate_control(mode, layers);
        let mut begin_coding = vk::VideoBeginCodingInfoKHR::default()
            .video_session(self.session)
            .video_session_parameters(self.parameters)
            .reference_slots(bound);
        let mut start_over = vk::VideoCodingControlInfoKHR::default()
            .flags(
                vk::VideoCodingControlFlagsKHR::RESET
                    | vk::VideoCodingControlFlagsKHR::ENCODE_RATE_CONTROL,
            )
            .push_next(&mut rate_at_control);
        if uses_rate_control {
            start_over = start_over.push_next(&mut h264_rate_at_control);
        }
        if !is_first_frame {
            begin_coding = begin_coding.push_next(&mut rate_at_begin);
        }
        if !is_first_frame && uses_rate_control {
            begin_coding = begin_coding.push_next(&mut h264_rate_at_begin);
        }
        let end_coding = vk::VideoEndCodingInfoKHR::default();

        let slice_header = slice_header(numbers.is_keyframe);
        let mut slice =
            vk::VideoEncodeH264NaluSliceInfoKHR::default().std_slice_header(&slice_header);
        if !uses_rate_control {
            slice = slice.constant_qp(QUALITY_WITHOUT_RATE_CONTROL);
        }
        let slices = [slice];
        let lists = reference_lists(old_numbers.map(|_| old_slot_index as u8));
        let mut std_picture = std_picture_info(numbers);
        std_picture.pRefLists = &lists;
        let mut h264_picture = vk::VideoEncodeH264PictureInfoKHR::default()
            .nalu_slice_entries(&slices)
            .std_picture_info(&std_picture);
        let encode = vk::VideoEncodeInfoKHR::default()
            .dst_buffer(self.bitstream)
            .dst_buffer_offset(0)
            .dst_buffer_range(self.bitstream_size)
            .src_picture_resource(source_picture)
            .setup_reference_slot(&new_slot)
            .reference_slots(referenced)
            .push_next(&mut h264_picture);

        let mut changes = vec![self.input_to_encode()];
        if is_first_frame {
            changes.push(self.references_to_encode());
        }
        let dependencies = vk::DependencyInfo::default().image_memory_barriers(&changes);
        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        let no_flags = vk::QueryControlFlags::empty();
        unsafe {
            device.begin_command_buffer(commands, &begin_info)?;
            device.cmd_pipeline_barrier2(commands, &dependencies);
            device.cmd_reset_query_pool(commands, self.query_pool, 0, 1);
            (video.cmd_begin_video_coding_khr)(commands, &begin_coding);
            if is_first_frame {
                (video.cmd_control_video_coding_khr)(commands, &start_over);
            }
            device.cmd_begin_query(commands, self.query_pool, 0, no_flags);
            (self.card.video_encode.fp().cmd_encode_video_khr)(commands, &encode);
            device.cmd_end_query(commands, self.query_pool, 0);
            (video.cmd_end_video_coding_khr)(commands, &end_coding);
            device.end_command_buffer(commands)?;
        }
        Ok(())
    }

    fn picture_resource(&self, view: vk::ImageView) -> vk::VideoPictureResourceInfoKHR<'static> {
        vk::VideoPictureResourceInfoKHR::default()
            .coded_extent(self.coded_extent())
            .image_view_binding(view)
    }

    fn rate_control_mode(&self) -> vk::VideoEncodeRateControlModeFlagsKHR {
        let offered = self.limits.rate_control;
        let steady = vk::VideoEncodeRateControlModeFlagsKHR::CBR;
        let varying = vk::VideoEncodeRateControlModeFlagsKHR::VBR;
        if offered.contains(steady) {
            steady
        } else if offered.contains(varying) {
            varying
        } else {
            vk::VideoEncodeRateControlModeFlagsKHR::DISABLED
        }
    }

    fn rate_control_layer(&self) -> vk::VideoEncodeRateControlLayerInfoKHR<'static> {
        let bits_per_second = self.settings.bits_per_second as u64;
        vk::VideoEncodeRateControlLayerInfoKHR::default()
            .average_bitrate(bits_per_second)
            .max_bitrate(bits_per_second)
            .frame_rate_numerator(self.settings.frames_per_second.round() as u32)
            .frame_rate_denominator(1)
    }

    fn input_to_encode(&self) -> vk::ImageMemoryBarrier2<'static> {
        vk::ImageMemoryBarrier2::default()
            .dst_stage_mask(vk::PipelineStageFlags2::VIDEO_ENCODE_KHR)
            .dst_access_mask(vk::AccessFlags2::VIDEO_ENCODE_READ_KHR)
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::VIDEO_ENCODE_SRC_KHR)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(self.input.image)
            .subresource_range(layers(1))
    }

    fn references_to_encode(&self) -> vk::ImageMemoryBarrier2<'static> {
        vk::ImageMemoryBarrier2::default()
            .dst_stage_mask(vk::PipelineStageFlags2::VIDEO_ENCODE_KHR)
            .dst_access_mask(
                vk::AccessFlags2::VIDEO_ENCODE_READ_KHR | vk::AccessFlags2::VIDEO_ENCODE_WRITE_KHR,
            )
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::VIDEO_ENCODE_DPB_KHR)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(self.references.image)
            .subresource_range(layers(REFERENCE_PICTURES as u32))
    }

    fn read_bitstream(&self, h264: &mut Vec<u8>) -> Result<(), VideoError> {
        let device = &self.card.device;
        let mut feedback = [Feedback::default()];
        let flags = vk::QueryResultFlags::WITH_STATUS_KHR | vk::QueryResultFlags::WAIT;
        unsafe { device.get_query_pool_results(self.query_pool, 0, &mut feedback, flags) }?;
        let feedback = feedback[0];
        if feedback.status != vk::QueryResultStatusKHR::COMPLETE.as_raw() {
            let status = feedback.status;
            return Err(VideoError::Card(format!(
                "encoding ended with status {status}"
            )));
        }
        let end = feedback.offset as u64 + feedback.bytes as u64;
        if end > self.bitstream_size {
            return Err(VideoError::Card(String::from("the frame is too large")));
        }
        let map_flags = vk::MemoryMapFlags::empty();
        unsafe {
            let start = device.map_memory(self.bitstream_memory, 0, end, map_flags)?;
            let bytes = std::slice::from_raw_parts(start.cast::<u8>(), end as usize);
            h264.extend_from_slice(&bytes[feedback.offset as usize..]);
            device.unmap_memory(self.bitstream_memory);
        }
        Ok(())
    }
}

impl Drop for CardEncoder {
    fn drop(&mut self) {
        let device = &self.card.device;
        let video = self.card.video.fp();
        unsafe {
            let _ = device.device_wait_idle();
            device.destroy_descriptor_pool(self.descriptor_pool, None);
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
            device.destroy_shader_module(self.shader, None);
            device.destroy_query_pool(self.query_pool, None);
            (video.destroy_video_session_parameters_khr)(
                device.handle(),
                self.parameters,
                ptr::null(),
            );
            (video.destroy_video_session_khr)(device.handle(), self.session, ptr::null());
            for memory in &self.session_memories {
                device.free_memory(*memory, None);
            }
            device.destroy_buffer(self.bitstream, None);
            device.free_memory(self.bitstream_memory, None);
            device.destroy_buffer(self.upload, None);
            device.free_memory(self.upload_memory, None);
            device.destroy_image_view(self.reference_views[1], None);
            for owned in [
                &self.references,
                &self.input,
                &self.colour,
                &self.brightness,
                &self.source,
            ] {
                device.destroy_image_view(owned.view, None);
                device.destroy_image(owned.image, None);
                device.free_memory(owned.memory, None);
            }
        }
    }
}

fn limits_of(card: &Card, size: CodedSize) -> Result<Limits, VideoError> {
    let mut h264_profile = h264_profile();
    let mut usage_hints = usage_hints();
    let profile = video_profile(&mut h264_profile, &mut usage_hints);
    let mut h264_limits = vk::VideoEncodeH264CapabilitiesKHR::default();
    let mut encode_limits = vk::VideoEncodeCapabilitiesKHR::default();
    let mut limits = vk::VideoCapabilitiesKHR::default()
        .push_next(&mut encode_limits)
        .push_next(&mut h264_limits);
    let ask = card
        .video_instance
        .fp()
        .get_physical_device_video_capabilities_khr;
    let asked = unsafe { ask(card.physical_device, &profile, &mut limits) };
    if let Err(error) = asked.result() {
        return Err(VideoError::NoCardEncoder(format!(
            "the card's encoder cannot do H.264 high profile: {error:?}"
        )));
    }
    let largest = limits.max_coded_extent;
    let smallest = limits.min_coded_extent;
    let fits = size.coded_width <= largest.width
        && size.coded_height <= largest.height
        && size.coded_width >= smallest.width
        && size.coded_height >= smallest.height;
    if !fits {
        return Err(VideoError::NoCardEncoder(format!(
            "the card's encoder takes pictures up to {}x{}",
            largest.width, largest.height
        )));
    }
    if limits.max_dpb_slots < REFERENCE_PICTURES as u32 {
        return Err(VideoError::NoCardEncoder(String::from(
            "the card's encoder keeps too few pictures",
        )));
    }
    let found = Limits {
        header_version: limits.std_header_version,
        bitstream_size_step: limits.min_bitstream_buffer_size_alignment,
        rate_control: encode_limits.rate_control_modes,
    };
    if h264_limits.requires_gop_remaining_frames == vk::TRUE {
        return Err(VideoError::NoCardEncoder(String::from(
            "the card's encoder wants to be told how many frames are left",
        )));
    }
    Ok(found)
}

fn h264_profile() -> vk::VideoEncodeH264ProfileInfoKHR<'static> {
    vk::VideoEncodeH264ProfileInfoKHR::default()
        .std_profile_idc(h264::StdVideoH264ProfileIdc_STD_VIDEO_H264_PROFILE_IDC_HIGH)
}

fn usage_hints() -> vk::VideoEncodeUsageInfoKHR<'static> {
    vk::VideoEncodeUsageInfoKHR::default()
        .video_usage_hints(vk::VideoEncodeUsageFlagsKHR::STREAMING)
        .video_content_hints(vk::VideoEncodeContentFlagsKHR::RENDERED)
        .tuning_mode(vk::VideoEncodeTuningModeKHR::ULTRA_LOW_LATENCY)
}

fn video_profile<'a>(
    h264_profile: &'a mut vk::VideoEncodeH264ProfileInfoKHR<'static>,
    usage_hints: &'a mut vk::VideoEncodeUsageInfoKHR<'static>,
) -> vk::VideoProfileInfoKHR<'a> {
    vk::VideoProfileInfoKHR::default()
        .video_codec_operation(vk::VideoCodecOperationFlagsKHR::ENCODE_H264)
        .chroma_subsampling(vk::VideoChromaSubsamplingFlagsKHR::TYPE_420)
        .luma_bit_depth(vk::VideoComponentBitDepthFlagsKHR::TYPE_8)
        .chroma_bit_depth(vk::VideoComponentBitDepthFlagsKHR::TYPE_8)
        .push_next(h264_profile)
        .push_next(usage_hints)
}

fn h264_rate_control() -> vk::VideoEncodeH264RateControlInfoKHR<'static> {
    vk::VideoEncodeH264RateControlInfoKHR::default().temporal_layer_count(1)
}

fn rate_control<'a>(
    mode: vk::VideoEncodeRateControlModeFlagsKHR,
    layers: &'a [vk::VideoEncodeRateControlLayerInfoKHR<'a>],
) -> vk::VideoEncodeRateControlInfoKHR<'a> {
    let mut rate = vk::VideoEncodeRateControlInfoKHR::default()
        .rate_control_mode(mode)
        .layers(layers);
    if !layers.is_empty() {
        rate = rate
            .virtual_buffer_size_in_ms(VIRTUAL_BUFFER_MILLIS)
            .initial_virtual_buffer_size_in_ms(VIRTUAL_BUFFER_MILLIS / 2);
    }
    rate
}

fn sequence_parameters(size: CodedSize) -> h264::StdVideoH264SequenceParameterSet {
    let mut sequence: h264::StdVideoH264SequenceParameterSet = unsafe { std::mem::zeroed() };
    sequence.flags.set_frame_mbs_only_flag(1);
    sequence.flags.set_direct_8x8_inference_flag(1);
    sequence.flags.set_vui_parameters_present_flag(1);
    sequence.profile_idc = h264::StdVideoH264ProfileIdc_STD_VIDEO_H264_PROFILE_IDC_HIGH;
    sequence.chroma_format_idc =
        h264::StdVideoH264ChromaFormatIdc_STD_VIDEO_H264_CHROMA_FORMAT_IDC_420;
    sequence.log2_max_frame_num_minus4 = LOG2_MOST_FRAME_NUMBERS_MINUS_4;
    sequence.pic_order_cnt_type = h264::StdVideoH264PocType_STD_VIDEO_H264_POC_TYPE_0;
    sequence.log2_max_pic_order_cnt_lsb_minus4 = LOG2_MOST_PICTURE_ORDERS_MINUS_4;
    sequence.max_num_ref_frames = 1;
    sequence.pic_width_in_mbs_minus1 = size.macroblocks_wide() - 1;
    sequence.pic_height_in_map_units_minus1 = size.macroblocks_high() - 1;
    if size.is_cropped() {
        sequence.flags.set_frame_cropping_flag(1);
        sequence.frame_crop_right_offset = size.crop_right();
        sequence.frame_crop_bottom_offset = size.crop_bottom();
    }
    sequence
}

fn colour_description(frames_per_second: f32) -> h264::StdVideoH264SequenceParameterSetVui {
    let mut colours: h264::StdVideoH264SequenceParameterSetVui = unsafe { std::mem::zeroed() };
    colours.flags.set_video_signal_type_present_flag(1);
    colours.flags.set_color_description_present_flag(1);
    colours.flags.set_timing_info_present_flag(1);
    colours.flags.set_fixed_frame_rate_flag(1);
    colours.flags.set_bitstream_restriction_flag(1);
    colours.video_format = 5;
    colours.colour_primaries = SRGB_PRIMARIES;
    colours.transfer_characteristics = SRGB_CURVE;
    colours.matrix_coefficients = BT601_MATRIX;
    colours.num_units_in_tick = 1;
    colours.time_scale = frames_per_second.round() as u32 * 2;
    colours.max_num_reorder_frames = 0;
    colours.max_dec_frame_buffering = 1;
    colours
}

fn picture_parameters() -> h264::StdVideoH264PictureParameterSet {
    let mut picture: h264::StdVideoH264PictureParameterSet = unsafe { std::mem::zeroed() };
    picture.flags.set_transform_8x8_mode_flag(1);
    picture.flags.set_entropy_coding_mode_flag(1);
    picture.flags.set_deblocking_filter_control_present_flag(1);
    picture
}

fn picture_type(numbers: FrameNumbers) -> h264::StdVideoH264PictureType {
    if numbers.is_keyframe {
        h264::StdVideoH264PictureType_STD_VIDEO_H264_PICTURE_TYPE_IDR
    } else {
        h264::StdVideoH264PictureType_STD_VIDEO_H264_PICTURE_TYPE_P
    }
}

fn reference_info(numbers: FrameNumbers) -> h264::StdVideoEncodeH264ReferenceInfo {
    let mut reference: h264::StdVideoEncodeH264ReferenceInfo = unsafe { std::mem::zeroed() };
    reference.primary_pic_type = picture_type(numbers);
    reference.FrameNum = numbers.frame_number;
    reference.PicOrderCnt = numbers.picture_order;
    reference
}

fn std_picture_info(numbers: FrameNumbers) -> h264::StdVideoEncodeH264PictureInfo {
    let mut picture: h264::StdVideoEncodeH264PictureInfo = unsafe { std::mem::zeroed() };
    picture.flags.set_is_reference(1);
    if numbers.is_keyframe {
        picture.flags.set_IdrPicFlag(1);
    }
    picture.idr_pic_id = numbers.keyframe_id;
    picture.primary_pic_type = picture_type(numbers);
    picture.frame_num = numbers.frame_number;
    picture.PicOrderCnt = numbers.picture_order;
    picture
}

fn reference_lists(old_slot: Option<u8>) -> h264::StdVideoEncodeH264ReferenceListsInfo {
    let mut lists: h264::StdVideoEncodeH264ReferenceListsInfo = unsafe { std::mem::zeroed() };
    lists.RefPicList0 = [NO_REFERENCE; 32];
    lists.RefPicList1 = [NO_REFERENCE; 32];
    if let Some(old_slot) = old_slot {
        lists.RefPicList0[0] = old_slot;
    }
    lists
}

fn slice_header(is_keyframe: bool) -> h264::StdVideoEncodeH264SliceHeader {
    let mut header: h264::StdVideoEncodeH264SliceHeader = unsafe { std::mem::zeroed() };
    header.slice_type = if is_keyframe {
        h264::StdVideoH264SliceType_STD_VIDEO_H264_SLICE_TYPE_I
    } else {
        h264::StdVideoH264SliceType_STD_VIDEO_H264_SLICE_TYPE_P
    };
    header
}

fn source_info(width: u32, height: u32) -> vk::ImageCreateInfo<'static> {
    let size = vk::Extent2D { width, height };
    let usage = vk::ImageUsageFlags::SAMPLED
        | vk::ImageUsageFlags::TRANSFER_SRC
        | vk::ImageUsageFlags::TRANSFER_DST;
    plain_image_info(size, vk::Format::R8G8B8A8_SRGB, usage)
        .flags(vk::ImageCreateFlags::MUTABLE_FORMAT)
}

fn plain_image_info(
    size: vk::Extent2D,
    format: vk::Format,
    usage: vk::ImageUsageFlags,
) -> vk::ImageCreateInfo<'static> {
    vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D {
            width: size.width,
            height: size.height,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
}

fn fill(
    card: &Card,
    owned: &mut Owned,
    image_info: &vk::ImageCreateInfo,
    view_format: vk::Format,
) -> Result<(), VideoError> {
    let device = &card.device;
    unsafe {
        owned.image = device.create_image(image_info, None)?;
        let needs = device.get_image_memory_requirements(owned.image);
        owned.memory = card.allocate(needs, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
        device.bind_image_memory(owned.image, owned.memory, 0)?;
        let view_info = view_info(owned.image, view_format, 0);
        owned.view = device.create_image_view(&view_info, None)?;
    }
    Ok(())
}

fn view_info(image: vk::Image, format: vk::Format, layer: u32) -> vk::ImageViewCreateInfo<'static> {
    let one_layer = vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: layer,
        layer_count: 1,
    };
    vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(one_layer)
}

fn layers(count: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: count,
    }
}

fn one_layer(aspect: vk::ImageAspectFlags) -> vk::ImageSubresourceLayers {
    vk::ImageSubresourceLayers {
        aspect_mask: aspect,
        mip_level: 0,
        base_array_layer: 0,
        layer_count: 1,
    }
}

fn layout_change(
    image: vk::Image,
    from: vk::ImageLayout,
    to: vk::ImageLayout,
) -> vk::ImageMemoryBarrier<'static> {
    let any = vk::AccessFlags::SHADER_READ
        | vk::AccessFlags::SHADER_WRITE
        | vk::AccessFlags::TRANSFER_READ
        | vk::AccessFlags::TRANSFER_WRITE;
    vk::ImageMemoryBarrier::default()
        .old_layout(from)
        .new_layout(to)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .src_access_mask(any)
        .dst_access_mask(any)
        .image(image)
        .subresource_range(layers(1))
}

unsafe fn change(
    device: &ash::Device,
    commands: vk::CommandBuffer,
    changes: &[vk::ImageMemoryBarrier],
) {
    let no_flags = vk::DependencyFlags::empty();
    unsafe {
        device.cmd_pipeline_barrier(
            commands,
            ALL_COMMANDS,
            ALL_COMMANDS,
            no_flags,
            &[],
            &[],
            changes,
        );
    }
}

fn binding(number: u32, kind: vk::DescriptorType) -> vk::DescriptorSetLayoutBinding<'static> {
    vk::DescriptorSetLayoutBinding::default()
        .binding(number)
        .descriptor_type(kind)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::COMPUTE)
}

fn pool_size(kind: vk::DescriptorType, count: u32) -> vk::DescriptorPoolSize {
    vk::DescriptorPoolSize {
        ty: kind,
        descriptor_count: count,
    }
}

fn picture_binding(view: vk::ImageView, layout: vk::ImageLayout) -> vk::DescriptorImageInfo {
    vk::DescriptorImageInfo {
        sampler: vk::Sampler::null(),
        image_view: view,
        image_layout: layout,
    }
}

fn shader_words(bytes: &[u8]) -> Vec<u32> {
    let mut words = Vec::new();
    let mut read = 0;
    while read + 4 <= bytes.len() {
        let word = [
            bytes[read],
            bytes[read + 1],
            bytes[read + 2],
            bytes[read + 3],
        ];
        words.push(u32::from_le_bytes(word));
        read += 4;
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Decoder;

    const WIDTH: usize = 640;
    const HEIGHT: usize = 360;
    const CLOSE_ENOUGH: f64 = 6.0;
    const SETTINGS: EncoderSettings = EncoderSettings {
        bits_per_second: 8_000_000,
        frames_per_second: 90.0,
        frames_between_keyframes: 4,
    };

    fn moving_picture(frame_number: usize) -> Picture {
        let mut rgb = Vec::new();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let shifted_x = (x + frame_number * 4) % WIDTH;
                rgb.push((shifted_x * 255 / WIDTH) as u8);
                rgb.push((y * 255 / HEIGHT) as u8);
                rgb.push(128);
            }
        }
        Picture::new(WIDTH, HEIGHT, rgb).unwrap()
    }

    fn encoder_or_skip() -> Option<CardEncoder> {
        match CardEncoder::for_pictures(SETTINGS, WIDTH as u32, HEIGHT as u32) {
            Ok(encoder) => Some(encoder),
            Err(VideoError::NoCardEncoder(why)) => {
                println!("skipped: {why}");
                None
            }
            Err(error) => panic!("the card encoder failed: {error:?}"),
        }
    }

    #[test]
    fn pictures_encoded_on_the_card_decode_to_nearly_the_same_pictures() {
        let Some(mut encoder) = encoder_or_skip() else {
            return;
        };
        let mut decoder = Decoder::new().unwrap();

        for frame_number in 0..10 {
            let picture = moving_picture(frame_number);
            let encoded = encoder.encode(&picture).unwrap();
            let decoded = decoder.decode(&encoded.h264).unwrap().unwrap();

            assert_eq!(encoded.is_keyframe, frame_number % 4 == 0);
            assert_eq!((decoded.width(), decoded.height()), (WIDTH, HEIGHT));
            let difference = picture.average_difference(&decoded).unwrap();
            assert!(
                difference < CLOSE_ENOUGH,
                "frame {frame_number}: {difference}"
            );
        }
    }

    #[test]
    fn a_requested_keyframe_can_be_decoded_on_its_own() {
        let Some(mut encoder) = encoder_or_skip() else {
            return;
        };
        encoder.encode(&moving_picture(0)).unwrap();
        encoder.encode(&moving_picture(1)).unwrap();

        encoder.request_keyframe();
        let encoded = encoder.encode(&moving_picture(2)).unwrap();
        let decoded = Decoder::new().unwrap().decode(&encoded.h264).unwrap();

        assert!(encoded.is_keyframe);
        assert!(decoded.is_some());
    }

    #[test]
    fn a_picture_of_the_wrong_size_is_refused() {
        let Some(mut encoder) = encoder_or_skip() else {
            return;
        };
        let small = Picture::new(2, 2, vec![0; 12]).unwrap();

        assert_eq!(encoder.encode(&small), Err(VideoError::BadPictureSize));
    }

    #[test]
    fn the_shader_is_read_as_whole_words() {
        assert_eq!(shader_words(&[1, 0, 0, 0, 2, 0, 0, 0, 9]), [1, 2]);
        assert_eq!(shader_words(CONVERTER)[0], 0x0723_0203);
    }

    #[test]
    fn a_picture_as_large_as_the_hmd_shows_can_be_encoded() {
        const HMD_WIDTH: usize = 3664;
        const HMD_HEIGHT: usize = 1920;
        let settings = EncoderSettings {
            bits_per_second: 60_000_000,
            frames_per_second: 90.0,
            frames_between_keyframes: 90,
        };
        let made = CardEncoder::for_pictures(settings, HMD_WIDTH as u32, HMD_HEIGHT as u32);
        let Ok(mut encoder) = made else {
            println!("skipped: {:?}", made.err());
            return;
        };
        let mut rgb = Vec::new();
        for y in 0..HMD_HEIGHT {
            for x in 0..HMD_WIDTH {
                rgb.push((x * 255 / HMD_WIDTH) as u8);
                rgb.push((y * 255 / HMD_HEIGHT) as u8);
                rgb.push(128);
            }
        }
        let picture = Picture::new(HMD_WIDTH, HMD_HEIGHT, rgb).unwrap();

        let keyframe = encoder.encode(&picture).unwrap();
        let after = encoder.encode(&picture).unwrap();
        let decoded = Decoder::new()
            .unwrap()
            .decode(&keyframe.h264)
            .unwrap()
            .unwrap();

        assert!(keyframe.is_keyframe);
        assert!(!after.is_keyframe);
        assert_eq!((decoded.width(), decoded.height()), (HMD_WIDTH, HMD_HEIGHT));
        let difference = picture.average_difference(&decoded).unwrap();
        assert!(difference < CLOSE_ENOUGH, "{difference}");
    }
}
