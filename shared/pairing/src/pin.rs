use crate::random_bytes;

const DIGITS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pin {
    digits: [u8; DIGITS],
}

impl Pin {
    pub fn random() -> Pin {
        let number = u32::from_le_bytes(random_bytes()) % 10_000;
        Pin::from_number(number)
    }

    pub fn from_text(text: &str) -> Option<Pin> {
        let text = text.trim();
        if text.len() != DIGITS || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let mut digits = [0; DIGITS];
        digits.copy_from_slice(text.as_bytes());
        Some(Pin { digits })
    }

    pub fn as_text(&self) -> String {
        String::from_utf8_lossy(&self.digits).into_owned()
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.digits
    }

    fn from_number(number: u32) -> Pin {
        let mut digits = [0; DIGITS];
        digits.copy_from_slice(format!("{number:04}").as_bytes());
        Pin { digits }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_is_four_digits() {
        assert_eq!(Pin::from_text("0412").unwrap().as_text(), "0412");
        assert_eq!(Pin::from_text(" 0412\n").unwrap().as_text(), "0412");
        assert_eq!(Pin::from_text("412"), None);
        assert_eq!(Pin::from_text("04123"), None);
        assert_eq!(Pin::from_text("04a2"), None);
    }

    #[test]
    fn a_small_number_keeps_its_zeros() {
        assert_eq!(Pin::from_number(7).as_text(), "0007");
    }

    #[test]
    fn a_random_pin_reads_back() {
        let pin = Pin::random();

        assert_eq!(Pin::from_text(&pin.as_text()), Some(pin));
    }
}
