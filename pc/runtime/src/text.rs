use std::ffi::c_char;

pub fn copy_into(target: &mut [c_char], text: &str) {
    let Some(longest) = target.len().checked_sub(1) else {
        return;
    };
    let length = text.len().min(longest);
    for (slot, byte) in target.iter_mut().zip(text.bytes().take(length)) {
        *slot = byte as c_char;
    }
    target[length] = 0;
}

pub fn read_from(source: &[c_char]) -> String {
    let mut bytes = Vec::new();
    for character in source {
        if *character == 0 {
            break;
        }
        bytes.push(*character as u8);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_up_to_the_first_zero() {
        let source = [121, 117, 109, 101, 0, 7, 7, 7];

        assert_eq!(read_from(&source), "yume");
    }

    #[test]
    fn text_without_a_zero_is_read_to_the_end() {
        let source = [121, 117, 109, 101];

        assert_eq!(read_from(&source), "yume");
    }

    #[test]
    fn text_is_copied_and_ends_with_a_zero() {
        let mut target = [7; 8];

        copy_into(&mut target, "yume");

        assert_eq!(target, [121, 117, 109, 101, 0, 7, 7, 7]);
    }

    #[test]
    fn text_that_is_too_long_is_cut_and_still_ends_with_a_zero() {
        let mut target = [7; 4];

        copy_into(&mut target, "yumeVR");

        assert_eq!(target, [121, 117, 109, 0]);
    }

    #[test]
    fn an_empty_target_is_left_alone() {
        let mut target: [c_char; 0] = [];

        copy_into(&mut target, "yume");
    }
}
