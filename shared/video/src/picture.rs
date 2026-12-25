use crate::VideoError;

const BYTES_PER_PIXEL: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

impl Picture {
    pub fn new(width: usize, height: usize, rgb: Vec<u8>) -> Result<Picture, VideoError> {
        let is_even = width.is_multiple_of(2) && height.is_multiple_of(2);
        let is_empty = width == 0 || height == 0;
        if !is_even || is_empty || rgb.len() != width * height * BYTES_PER_PIXEL {
            return Err(VideoError::BadPictureSize);
        }
        Ok(Picture { width, height, rgb })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn rgb(&self) -> &[u8] {
        &self.rgb
    }

    pub fn average_difference(&self, other: &Picture) -> Option<f64> {
        if self.width != other.width || self.height != other.height {
            return None;
        }
        let mut total = 0;
        for (ours, theirs) in self.rgb.iter().zip(&other.rgb) {
            total += u64::from(ours.abs_diff(*theirs));
        }
        Some(total as f64 / self.rgb.len() as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_remembers_its_size_and_pixels() {
        let picture = Picture::new(2, 2, vec![9; 12]).unwrap();

        assert_eq!(picture.width(), 2);
        assert_eq!(picture.height(), 2);
        assert_eq!(picture.rgb(), [9; 12]);
    }

    #[test]
    fn the_pixels_must_match_the_size() {
        assert_eq!(
            Picture::new(2, 2, vec![0; 11]),
            Err(VideoError::BadPictureSize)
        );
        assert_eq!(
            Picture::new(2, 2, vec![0; 13]),
            Err(VideoError::BadPictureSize)
        );
    }

    #[test]
    fn odd_and_empty_sizes_are_refused() {
        assert_eq!(
            Picture::new(3, 2, vec![0; 18]),
            Err(VideoError::BadPictureSize)
        );
        assert_eq!(
            Picture::new(2, 3, vec![0; 18]),
            Err(VideoError::BadPictureSize)
        );
        assert_eq!(Picture::new(0, 0, vec![]), Err(VideoError::BadPictureSize));
    }

    #[test]
    fn identical_pictures_have_no_difference() {
        let picture = Picture::new(2, 2, vec![9; 12]).unwrap();

        assert_eq!(picture.average_difference(&picture), Some(0.0));
    }

    #[test]
    fn the_difference_is_the_average_over_every_colour_value() {
        let dark = Picture::new(2, 2, vec![10; 12]).unwrap();
        let mut lighter_pixels = vec![10; 12];
        lighter_pixels[0] = 22;
        let lighter = Picture::new(2, 2, lighter_pixels).unwrap();

        assert_eq!(dark.average_difference(&lighter), Some(1.0));
        assert_eq!(lighter.average_difference(&dark), Some(1.0));
    }

    #[test]
    fn pictures_of_different_sizes_cannot_be_compared() {
        let small = Picture::new(2, 2, vec![0; 12]).unwrap();
        let wide = Picture::new(4, 2, vec![0; 24]).unwrap();

        assert_eq!(small.average_difference(&wide), None);
    }
}
