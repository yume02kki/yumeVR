use crate::BodyError;
use crate::bytes::read_u16;

pub const LONGEST_NAME: usize = 64;

const BATTERIES: usize = 3;
const EYE_DISTANCE_SIZE: usize = 2;
const NAME_AT: usize = BATTERIES + EYE_DISTANCE_SIZE;
const NOT_KNOWN: u16 = 0;
const UNKNOWN: u8 = 255;
const FULL: u8 = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceStatus {
    pub head_battery: Option<u8>,
    pub left_battery: Option<u8>,
    pub right_battery: Option<u8>,
    /// How far apart the HMD's lenses are set, in tenths of a millimetre: 630 is 63 mm. None
    /// when the HMD doesn't know.
    pub eye_distance: Option<u16>,
    pub name: String,
}

impl DeviceStatus {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for battery in [self.head_battery, self.left_battery, self.right_battery] {
            bytes.push(battery_byte(battery));
        }
        let eye_distance = self.eye_distance.unwrap_or(NOT_KNOWN);
        bytes.extend_from_slice(&eye_distance.to_le_bytes());
        bytes.extend_from_slice(shortened(&self.name).as_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<DeviceStatus, BodyError> {
        if bytes.len() < NAME_AT || bytes.len() > NAME_AT + LONGEST_NAME {
            return Err(BodyError::WrongLength);
        }
        let Ok(name) = std::str::from_utf8(&bytes[NAME_AT..]) else {
            return Err(BodyError::NameIsNotText);
        };
        let eye_distance = read_u16(bytes, BATTERIES);
        Ok(DeviceStatus {
            head_battery: read_battery(bytes[0])?,
            left_battery: read_battery(bytes[1])?,
            right_battery: read_battery(bytes[2])?,
            eye_distance: (eye_distance != NOT_KNOWN).then_some(eye_distance),
            name: String::from(name),
        })
    }
}

fn battery_byte(battery: Option<u8>) -> u8 {
    match battery {
        Some(percent) => percent.min(FULL),
        None => UNKNOWN,
    }
}

fn read_battery(byte: u8) -> Result<Option<u8>, BodyError> {
    match byte {
        UNKNOWN => Ok(None),
        percent if percent <= FULL => Ok(Some(percent)),
        other => Err(BodyError::BatteryOutOfRange(other)),
    }
}

fn shortened(name: &str) -> &str {
    let mut end = name.len().min(LONGEST_NAME);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quest() -> DeviceStatus {
        DeviceStatus {
            head_battery: Some(82),
            left_battery: Some(64),
            right_battery: None,
            eye_distance: Some(625),
            name: String::from("Quest 3"),
        }
    }

    #[test]
    fn three_batteries_come_first_then_the_eye_distance_and_the_name_is_the_rest() {
        let bytes = quest().to_bytes();

        assert_eq!(&bytes[..3], [82, 64, 255]);
        assert_eq!(bytes[3..5], 625u16.to_le_bytes());
        assert_eq!(&bytes[5..], b"Quest 3");
    }

    #[test]
    fn an_eye_distance_that_is_not_known_is_sent_as_zero() {
        let mut status = quest();
        status.eye_distance = None;
        let bytes = status.to_bytes();

        assert_eq!(bytes[3..5], [0, 0]);
        assert_eq!(DeviceStatus::from_bytes(&bytes), Ok(status));
    }

    #[test]
    fn it_reads_back_the_same() {
        assert_eq!(DeviceStatus::from_bytes(&quest().to_bytes()), Ok(quest()));
    }

    #[test]
    fn a_battery_over_one_hundred_is_sent_as_full() {
        let mut status = quest();
        status.head_battery = Some(130);

        assert_eq!(status.to_bytes()[0], 100);
    }

    #[test]
    fn a_battery_byte_between_full_and_unknown_is_refused() {
        let mut bytes = quest().to_bytes();
        bytes[1] = 101;

        assert_eq!(
            DeviceStatus::from_bytes(&bytes),
            Err(BodyError::BatteryOutOfRange(101))
        );
    }

    #[test]
    fn a_long_name_is_cut_at_a_whole_letter() {
        let mut status = quest();
        status.name = "é".repeat(40);

        let bytes = status.to_bytes();

        assert_eq!(bytes.len(), 5 + 64);
        assert!(DeviceStatus::from_bytes(&bytes).is_ok());
    }

    #[test]
    fn a_body_that_is_too_short_or_too_long_is_refused() {
        assert_eq!(
            DeviceStatus::from_bytes(&[1, 2, 3, 4]),
            Err(BodyError::WrongLength)
        );
        assert_eq!(
            DeviceStatus::from_bytes(&[50; 5 + 65]),
            Err(BodyError::WrongLength)
        );
    }

    #[test]
    fn a_name_that_is_not_text_is_refused() {
        assert_eq!(
            DeviceStatus::from_bytes(&[1, 2, 3, 0, 0, 0xFF, 0xFE]),
            Err(BodyError::NameIsNotText)
        );
    }
}
