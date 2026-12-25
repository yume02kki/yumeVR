#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageType {
    Hello = 1,
    Config = 2,
    Ready = 3,
    Bye = 4,
    Ping = 5,
    Pong = 6,
    Pose = 7,
    VideoFrame = 8,
    Vibration = 9,
    GameSound = 10,
    MicSound = 11,
    DeviceStatus = 12,
    PairStart = 13,
    PairAnswer = 14,
    PairResult = 15,
    SessionStart = 16,
    SessionAnswer = 17,
    VideoReport = 18,
}

impl MessageType {
    pub fn is_sent_before_a_session(self) -> bool {
        matches!(
            self,
            MessageType::PairStart
                | MessageType::PairAnswer
                | MessageType::PairResult
                | MessageType::SessionStart
                | MessageType::SessionAnswer
        )
    }

    pub fn to_byte(self) -> u8 {
        self as u8
    }

    pub fn from_byte(byte: u8) -> Option<MessageType> {
        match byte {
            1 => Some(MessageType::Hello),
            2 => Some(MessageType::Config),
            3 => Some(MessageType::Ready),
            4 => Some(MessageType::Bye),
            5 => Some(MessageType::Ping),
            6 => Some(MessageType::Pong),
            7 => Some(MessageType::Pose),
            8 => Some(MessageType::VideoFrame),
            9 => Some(MessageType::Vibration),
            10 => Some(MessageType::GameSound),
            11 => Some(MessageType::MicSound),
            12 => Some(MessageType::DeviceStatus),
            13 => Some(MessageType::PairStart),
            14 => Some(MessageType::PairAnswer),
            15 => Some(MessageType::PairResult),
            16 => Some(MessageType::SessionStart),
            17 => Some(MessageType::SessionAnswer),
            18 => Some(MessageType::VideoReport),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_from_the_protocol_table_round_trips() {
        for byte in 1..=18 {
            let message_type = MessageType::from_byte(byte).unwrap();

            assert_eq!(message_type.to_byte(), byte);
        }
    }

    #[test]
    fn numbers_outside_the_table_are_refused() {
        assert_eq!(MessageType::from_byte(0), None);
        assert_eq!(MessageType::from_byte(19), None);
        assert_eq!(MessageType::from_byte(255), None);
    }

    #[test]
    fn pose_is_number_seven() {
        assert_eq!(MessageType::Pose.to_byte(), 7);
    }
}
