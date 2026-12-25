const MACROBLOCK: u32 = 16;
const MOST_FRAME_NUMBERS: u32 = 256;
const MOST_PICTURE_ORDERS: u32 = 256;

pub const LOG2_MOST_FRAME_NUMBERS_MINUS_4: u8 = 4;
pub const LOG2_MOST_PICTURE_ORDERS_MINUS_4: u8 = 4;

pub const LEVEL_4_0: u32 = 10;
pub const LEVEL_4_2: u32 = 12;
pub const LEVEL_5_0: u32 = 13;
pub const LEVEL_5_1: u32 = 14;
pub const LEVEL_5_2: u32 = 15;

pub const HIGHEST_LEVEL_OUR_DECODERS_KNOW: u32 = LEVEL_5_2;

struct LevelLimit {
    level: u32,
    most_macroblocks: u32,
    most_macroblocks_per_second: u32,
}

const LEVEL_LIMITS: [LevelLimit; 5] = [
    limit(LEVEL_4_0, 8_192, 245_760),
    limit(LEVEL_4_2, 8_704, 522_240),
    limit(LEVEL_5_0, 22_080, 589_824),
    limit(LEVEL_5_1, 36_864, 983_040),
    limit(LEVEL_5_2, 36_864, 2_073_600),
];

const fn limit(level: u32, most_macroblocks: u32, most_macroblocks_per_second: u32) -> LevelLimit {
    LevelLimit {
        level,
        most_macroblocks,
        most_macroblocks_per_second,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodedSize {
    pub width: u32,
    pub height: u32,
    pub coded_width: u32,
    pub coded_height: u32,
}

impl CodedSize {
    pub fn for_picture(width: u32, height: u32) -> Option<CodedSize> {
        let is_even = width % 2 == 0 && height % 2 == 0;
        if width == 0 || height == 0 || !is_even {
            return None;
        }
        Some(CodedSize {
            width,
            height,
            coded_width: width.div_ceil(MACROBLOCK) * MACROBLOCK,
            coded_height: height.div_ceil(MACROBLOCK) * MACROBLOCK,
        })
    }

    pub fn macroblocks_wide(&self) -> u32 {
        self.coded_width / MACROBLOCK
    }

    pub fn macroblocks_high(&self) -> u32 {
        self.coded_height / MACROBLOCK
    }

    pub fn is_cropped(&self) -> bool {
        self.width != self.coded_width || self.height != self.coded_height
    }

    pub fn crop_right(&self) -> u32 {
        (self.coded_width - self.width) / 2
    }

    pub fn crop_bottom(&self) -> u32 {
        (self.coded_height - self.height) / 2
    }
}

pub fn level_for(size: CodedSize, frames_per_second: f32) -> u32 {
    let macroblocks = size.macroblocks_wide() * size.macroblocks_high();
    let per_second = macroblocks as f32 * frames_per_second;
    for limit in &LEVEL_LIMITS {
        let fits = macroblocks <= limit.most_macroblocks
            && per_second <= limit.most_macroblocks_per_second as f32;
        if fits {
            return limit.level;
        }
    }
    HIGHEST_LEVEL_OUR_DECODERS_KNOW
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameNumbers {
    pub is_keyframe: bool,
    pub frame_number: u32,
    pub picture_order: i32,
    pub keyframe_id: u16,
}

pub struct FrameCounter {
    frames_between_keyframes: u32,
    since_keyframe: u32,
    keyframes: u16,
    keyframe_wanted: bool,
}

impl FrameCounter {
    pub fn new(frames_between_keyframes: u32) -> FrameCounter {
        FrameCounter {
            frames_between_keyframes: frames_between_keyframes.max(1),
            since_keyframe: 0,
            keyframes: 0,
            keyframe_wanted: true,
        }
    }

    pub fn request_keyframe(&mut self) {
        self.keyframe_wanted = true;
    }

    pub fn next_frame(&mut self) -> FrameNumbers {
        let is_keyframe =
            self.keyframe_wanted || self.since_keyframe >= self.frames_between_keyframes;
        if is_keyframe {
            self.since_keyframe = 0;
            self.keyframes = self.keyframes.wrapping_add(1);
            self.keyframe_wanted = false;
        }
        let numbers = FrameNumbers {
            is_keyframe,
            frame_number: self.since_keyframe % MOST_FRAME_NUMBERS,
            picture_order: (self.since_keyframe % MOST_PICTURE_ORDERS) as i32,
            keyframe_id: self.keyframes,
        };
        self.since_keyframe += 1;
        numbers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HMD_SIZE: CodedSize = CodedSize {
        width: 3664,
        height: 1920,
        coded_width: 3664,
        coded_height: 1920,
    };

    #[test]
    fn the_hmd_picture_needs_no_cropping() {
        let size = CodedSize::for_picture(3664, 1920).unwrap();

        assert_eq!(size, HMD_SIZE);
        assert!(!size.is_cropped());
        assert_eq!(
            (size.macroblocks_wide(), size.macroblocks_high()),
            (229, 120)
        );
    }

    #[test]
    fn a_size_between_macroblocks_is_rounded_up_and_cropped_back() {
        let size = CodedSize::for_picture(640, 360).unwrap();

        assert_eq!((size.coded_width, size.coded_height), (640, 368));
        assert!(size.is_cropped());
        assert_eq!((size.crop_right(), size.crop_bottom()), (0, 4));
    }

    #[test]
    fn odd_and_empty_sizes_are_refused() {
        assert_eq!(CodedSize::for_picture(641, 360), None);
        assert_eq!(CodedSize::for_picture(640, 361), None);
        assert_eq!(CodedSize::for_picture(0, 360), None);
    }

    #[test]
    fn the_level_is_the_lowest_one_the_picture_fits() {
        let small = CodedSize::for_picture(640, 360).unwrap();
        let full_hd = CodedSize::for_picture(1920, 1080).unwrap();

        assert_eq!(level_for(small, 90.0), LEVEL_4_0);
        assert_eq!(level_for(full_hd, 60.0), LEVEL_4_2);
        assert_eq!(level_for(HMD_SIZE, 30.0), LEVEL_5_1);
        assert_eq!(level_for(HMD_SIZE, 72.0), LEVEL_5_2);
    }

    #[test]
    fn a_picture_past_every_level_we_use_gets_the_highest_one() {
        assert_eq!(level_for(HMD_SIZE, 90.0), LEVEL_5_2);
    }

    #[test]
    fn the_first_frame_is_a_keyframe_and_the_rest_count_up() {
        let mut counter = FrameCounter::new(90);

        let first = counter.next_frame();
        let second = counter.next_frame();
        let third = counter.next_frame();

        assert!(first.is_keyframe);
        assert_eq!((first.frame_number, first.picture_order), (0, 0));
        assert!(!second.is_keyframe);
        assert_eq!((second.frame_number, second.picture_order), (1, 1));
        assert_eq!((third.frame_number, third.picture_order), (2, 2));
        assert_eq!(third.keyframe_id, first.keyframe_id);
    }

    #[test]
    fn a_keyframe_comes_after_the_set_number_of_frames() {
        let mut counter = FrameCounter::new(3);
        let mut keyframes = Vec::new();

        for _ in 0..7 {
            keyframes.push(counter.next_frame().is_keyframe);
        }

        assert_eq!(keyframes, [true, false, false, true, false, false, true]);
    }

    #[test]
    fn a_requested_keyframe_comes_next_and_restarts_the_numbers() {
        let mut counter = FrameCounter::new(90);
        let first = counter.next_frame();
        counter.next_frame();

        counter.request_keyframe();
        let requested = counter.next_frame();
        let after = counter.next_frame();

        assert!(requested.is_keyframe);
        assert_eq!(requested.frame_number, 0);
        assert_ne!(requested.keyframe_id, first.keyframe_id);
        assert!(!after.is_keyframe);
        assert_eq!(after.frame_number, 1);
    }

    #[test]
    fn the_numbers_wrap_where_the_stream_says_they_do() {
        let mut counter = FrameCounter::new(1_000);
        let mut last = counter.next_frame();

        for _ in 0..256 {
            last = counter.next_frame();
        }

        assert_eq!(last.frame_number, 0);
        assert_eq!(last.picture_order, 0);
        assert!(!last.is_keyframe);
    }
}
