//! Draws the finished picture into the frame that is sent, squeezing each eye on the way.
//!
//! The unsafe calls are Vulkan calls. They are sound because everything made here is destroyed
//! in `destroy`, before the device, and the compositor waits for the card before it calls that.

use crate::compositor::CompositorError;
use crate::layout::{Area, area_for_view};
use crate::overlay_pass::{create_shader, create_view, scissor, viewport};
use ash::vk;

const VERTEX_SHADER: &[u8] = include_bytes!("../shaders/squeeze_vert.spv");
const FRAGMENT_SHADER: &[u8] = include_bytes!("../shaders/squeeze_frag.spv");
const FORMAT: vk::Format = vk::Format::R8G8B8A8_SRGB;
const CORNERS_DRAWN: u32 = 3;
const NUMBERS_FOR_AN_EYE: usize = 12;

/// How one eye is squeezed: the four numbers of `yume_common::Squeeze` across, then down.
pub type EyeSqueeze = [f32; 8];

/// Nothing is squeezed: the frame that is sent is the picture as it was drawn.
pub const NO_SQUEEZE: EyeSqueeze = [0.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0];

pub struct SqueezePass {
    width: u32,
    height: u32,
    eyes: Vec<EyeSqueeze>,
    render_pass: vk::RenderPass,
    frame_view: vk::ImageView,
    framebuffer: vk::Framebuffer,
    drawn_view: vk::ImageView,
    sampler: vk::Sampler,
    set_layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
}

impl SqueezePass {
    /// `drawn` is the picture to read, `frame` the one to draw into, `width` and `height` the
    /// frame's size. The eyes lie side by side in both.
    pub fn new(
        device: &ash::Device,
        drawn: vk::Image,
        frame: vk::Image,
        width: u32,
        height: u32,
        eyes: Vec<EyeSqueeze>,
    ) -> Result<SqueezePass, CompositorError> {
        let mut pass = SqueezePass {
            width,
            height,
            eyes,
            render_pass: vk::RenderPass::null(),
            frame_view: vk::ImageView::null(),
            framebuffer: vk::Framebuffer::null(),
            drawn_view: vk::ImageView::null(),
            sampler: vk::Sampler::null(),
            set_layout: vk::DescriptorSetLayout::null(),
            pool: vk::DescriptorPool::null(),
            set: vk::DescriptorSet::null(),
            pipeline_layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
        };
        pass.create_render_pass(device)?;
        pass.create_framebuffer(device, frame)?;
        pass.create_drawn_slot(device, drawn)?;
        pass.create_pipeline(device)?;
        Ok(pass)
    }

    /// The frame is wholly drawn over, so what it held before is not kept.
    fn create_render_pass(&mut self, device: &ash::Device) -> Result<(), CompositorError> {
        let drawn_into = vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL;
        let frame = vk::AttachmentDescription::default()
            .format(FORMAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::DONT_CARE)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(drawn_into)
            .final_layout(drawn_into);
        let attachment = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(drawn_into)];
        let subpass = vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&attachment);
        let attachments = [frame];
        let subpasses = [subpass];
        let info = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpasses);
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

    /// Makes the slot the shader reads the drawn picture through, and puts the picture in it.
    fn create_drawn_slot(
        &mut self,
        device: &ash::Device,
        drawn: vk::Image,
    ) -> Result<(), CompositorError> {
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
        self.drawn_view = create_view(device, drawn)?;
        let shown = [vk::DescriptorImageInfo::default()
            .sampler(self.sampler)
            .image_view(self.drawn_view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let write = vk::WriteDescriptorSet::default()
            .dst_set(self.set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&shown);
        unsafe { device.update_descriptor_sets(&[write], &[]) };
        Ok(())
    }

    fn create_pipeline(&mut self, device: &ash::Device) -> Result<(), CompositorError> {
        let numbers = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            .offset(0)
            .size(NUMBERS_FOR_AN_EYE as u32 * 4)];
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
        let drawn_over = [vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(false)
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blending = vk::PipelineColorBlendStateCreateInfo::default().attachments(&drawn_over);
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

    /// The drawn picture must be readable by shaders and the frame ready to be drawn into.
    pub unsafe fn draw(&self, device: &ash::Device, commands: vk::CommandBuffer) {
        let whole_frame = Area {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        };
        let begin = vk::RenderPassBeginInfo::default()
            .render_pass(self.render_pass)
            .framebuffer(self.framebuffer)
            .render_area(scissor(whole_frame));
        let graphics = vk::PipelineBindPoint::GRAPHICS;
        let layout = self.pipeline_layout;
        let eye_count = self.eyes.len() as u32;
        unsafe {
            device.cmd_begin_render_pass(commands, &begin, vk::SubpassContents::INLINE);
            device.cmd_bind_pipeline(commands, graphics, self.pipeline);
            device.cmd_bind_descriptor_sets(commands, graphics, layout, 0, &[self.set], &[]);
            for (eye, squeeze) in self.eyes.iter().enumerate() {
                let area = area_for_view(eye as u32, eye_count, self.width, self.height);
                let bytes = eye_bytes(squeeze, eye as u32, eye_count);
                device.cmd_set_viewport(commands, 0, &[viewport(area)]);
                device.cmd_set_scissor(commands, 0, &[scissor(area)]);
                let fragment = vk::ShaderStageFlags::FRAGMENT;
                device.cmd_push_constants(commands, layout, fragment, 0, &bytes);
                device.cmd_draw(commands, CORNERS_DRAWN, 1, 0, 0);
            }
            device.cmd_end_render_pass(commands);
        }
    }

    pub fn destroy(&mut self, device: &ash::Device) {
        unsafe {
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
            device.destroy_sampler(self.sampler, None);
            device.destroy_image_view(self.drawn_view, None);
            device.destroy_framebuffer(self.framebuffer, None);
            device.destroy_image_view(self.frame_view, None);
            device.destroy_render_pass(self.render_pass, None);
        }
    }
}

/// What the shader takes for one eye: its squeeze, then its part of the drawn picture as left,
/// top, width and height, where the whole picture is 1 wide and 1 high.
fn eye_bytes(squeeze: &EyeSqueeze, eye: u32, eye_count: u32) -> Vec<u8> {
    let width = 1.0 / eye_count as f32;
    let part = [eye as f32 * width, 0.0, width, 1.0];
    let mut bytes = Vec::with_capacity(NUMBERS_FOR_AN_EYE * 4);
    for number in squeeze.iter().chain(&part) {
        bytes.extend_from_slice(&number.to_ne_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_eye_reads_the_right_half_of_the_drawn_picture() {
        let bytes = eye_bytes(&NO_SQUEEZE, 1, 2);

        assert_eq!(bytes.len(), NUMBERS_FOR_AN_EYE * 4);
        assert_eq!(bytes[4..8], 1.0f32.to_ne_bytes());
        assert_eq!(bytes[32..36], 0.5f32.to_ne_bytes());
        assert_eq!(bytes[40..44], 0.5f32.to_ne_bytes());
        assert_eq!(bytes[44..48], 1.0f32.to_ne_bytes());
    }
}
