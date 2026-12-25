use crate::VideoError;
use crate::card::Card;
use ash::vk;

const ALL_COMMANDS: vk::PipelineStageFlags = vk::PipelineStageFlags::ALL_COMMANDS;

#[derive(Default)]
pub(crate) struct Owned {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
    pub view: vk::ImageView,
}

pub(crate) fn source_info(width: u32, height: u32) -> vk::ImageCreateInfo<'static> {
    let size = vk::Extent2D { width, height };
    let usage = vk::ImageUsageFlags::SAMPLED
        | vk::ImageUsageFlags::TRANSFER_SRC
        | vk::ImageUsageFlags::TRANSFER_DST
        | vk::ImageUsageFlags::COLOR_ATTACHMENT;
    plain_image_info(size, vk::Format::R8G8B8A8_SRGB, usage)
        .flags(vk::ImageCreateFlags::MUTABLE_FORMAT)
}

pub(crate) fn plain_image_info(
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

pub(crate) fn fill(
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

pub(crate) fn view_info(
    image: vk::Image,
    format: vk::Format,
    layer: u32,
) -> vk::ImageViewCreateInfo<'static> {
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

pub(crate) fn layers(count: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: count,
    }
}

pub(crate) fn one_layer(aspect: vk::ImageAspectFlags) -> vk::ImageSubresourceLayers {
    vk::ImageSubresourceLayers {
        aspect_mask: aspect,
        mip_level: 0,
        base_array_layer: 0,
        layer_count: 1,
    }
}

pub(crate) fn layout_change(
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

pub(crate) unsafe fn change(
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
