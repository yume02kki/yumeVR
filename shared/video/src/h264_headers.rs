use crate::h264_numbers::{
    CodedSize, FrameNumbers, LOG2_MOST_FRAME_NUMBERS_MINUS_4, LOG2_MOST_PICTURE_ORDERS_MINUS_4,
};
use ash::vk::native as h264;

const NO_REFERENCE: u8 = 0xFF;
const SRGB_PRIMARIES: u8 = 1;
const SRGB_CURVE: u8 = 13;
const BT601_MATRIX: u8 = 6;
const COMPONENT_VIDEO: u8 = 5;

pub(crate) fn sequence_parameters(size: CodedSize) -> h264::StdVideoH264SequenceParameterSet {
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

pub(crate) fn colour_description(
    frames_per_second: f32,
) -> h264::StdVideoH264SequenceParameterSetVui {
    let mut colours: h264::StdVideoH264SequenceParameterSetVui = unsafe { std::mem::zeroed() };
    colours.flags.set_video_signal_type_present_flag(1);
    colours.flags.set_color_description_present_flag(1);
    colours.flags.set_timing_info_present_flag(1);
    colours.flags.set_fixed_frame_rate_flag(1);
    colours.flags.set_bitstream_restriction_flag(1);
    colours.video_format = COMPONENT_VIDEO;
    colours.colour_primaries = SRGB_PRIMARIES;
    colours.transfer_characteristics = SRGB_CURVE;
    colours.matrix_coefficients = BT601_MATRIX;
    colours.num_units_in_tick = 1;
    colours.time_scale = frames_per_second.round() as u32 * 2;
    colours.max_num_reorder_frames = 0;
    colours.max_dec_frame_buffering = 1;
    colours
}

pub(crate) fn picture_parameters() -> h264::StdVideoH264PictureParameterSet {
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

pub(crate) fn reference_info(numbers: FrameNumbers) -> h264::StdVideoEncodeH264ReferenceInfo {
    let mut reference: h264::StdVideoEncodeH264ReferenceInfo = unsafe { std::mem::zeroed() };
    reference.primary_pic_type = picture_type(numbers);
    reference.FrameNum = numbers.frame_number;
    reference.PicOrderCnt = numbers.picture_order;
    reference
}

pub(crate) fn std_picture_info(numbers: FrameNumbers) -> h264::StdVideoEncodeH264PictureInfo {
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

pub(crate) fn reference_lists(old_slot: Option<u8>) -> h264::StdVideoEncodeH264ReferenceListsInfo {
    let mut lists: h264::StdVideoEncodeH264ReferenceListsInfo = unsafe { std::mem::zeroed() };
    lists.RefPicList0 = [NO_REFERENCE; 32];
    lists.RefPicList1 = [NO_REFERENCE; 32];
    if let Some(old_slot) = old_slot {
        lists.RefPicList0[0] = old_slot;
    }
    lists
}

pub(crate) fn slice_header(is_keyframe: bool) -> h264::StdVideoEncodeH264SliceHeader {
    let mut header: h264::StdVideoEncodeH264SliceHeader = unsafe { std::mem::zeroed() };
    header.slice_type = if is_keyframe {
        h264::StdVideoH264SliceType_STD_VIDEO_H264_SLICE_TYPE_I
    } else {
        h264::StdVideoH264SliceType_STD_VIDEO_H264_SLICE_TYPE_P
    };
    header
}
