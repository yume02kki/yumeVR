use openxr_sys as xr;

const LONGEST_PATH: usize = xr::MAX_PATH_LENGTH - 1;

#[derive(Default)]
pub struct Paths {
    texts: Vec<String>,
}

impl Paths {
    pub fn number_for(&mut self, text: &str) -> Result<u64, xr::Result> {
        if !text.starts_with('/') || text.len() > LONGEST_PATH {
            return Err(xr::Result::ERROR_PATH_FORMAT_INVALID);
        }
        if let Some(index) = self.texts.iter().position(|known| known == text) {
            return Ok(index as u64 + 1);
        }
        self.texts.push(String::from(text));
        Ok(self.texts.len() as u64)
    }

    pub fn text_of(&self, number: u64) -> Result<&str, xr::Result> {
        let Some(index) = number.checked_sub(1) else {
            return Err(xr::Result::ERROR_PATH_INVALID);
        };
        match self.texts.get(index as usize) {
            Some(text) => Ok(text),
            None => Err(xr::Result::ERROR_PATH_INVALID),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_gets_a_number_and_gives_its_text_back() {
        let mut paths = Paths::default();

        let number = paths.number_for("/user/hand/left").unwrap();

        assert_eq!(paths.text_of(number), Ok("/user/hand/left"));
    }

    #[test]
    fn the_same_text_always_gets_the_same_number() {
        let mut paths = Paths::default();

        let first = paths.number_for("/user/hand/left").unwrap();
        let other = paths.number_for("/user/hand/right").unwrap();
        let again = paths.number_for("/user/hand/left").unwrap();

        assert_eq!(first, again);
        assert_ne!(first, other);
    }

    #[test]
    fn no_path_gets_the_number_zero() {
        let mut paths = Paths::default();

        assert_ne!(paths.number_for("/user/head"), Ok(0));
        assert_eq!(paths.text_of(0), Err(xr::Result::ERROR_PATH_INVALID));
    }

    #[test]
    fn a_number_that_was_never_given_out_is_an_error() {
        let paths = Paths::default();

        assert_eq!(paths.text_of(5), Err(xr::Result::ERROR_PATH_INVALID));
    }

    #[test]
    fn a_path_must_start_with_a_slash() {
        let mut paths = Paths::default();

        assert_eq!(
            paths.number_for("user/hand/left"),
            Err(xr::Result::ERROR_PATH_FORMAT_INVALID)
        );
        assert_eq!(
            paths.number_for(""),
            Err(xr::Result::ERROR_PATH_FORMAT_INVALID)
        );
    }

    #[test]
    fn a_path_that_is_too_long_is_refused() {
        let mut paths = Paths::default();
        let longest = format!("/{}", "a".repeat(LONGEST_PATH - 1));
        let too_long = format!("/{}", "a".repeat(LONGEST_PATH));

        assert!(paths.number_for(&longest).is_ok());
        assert_eq!(
            paths.number_for(&too_long),
            Err(xr::Result::ERROR_PATH_FORMAT_INVALID)
        );
    }
}
