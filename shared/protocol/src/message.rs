use crate::{
    BodyError, Bye, Config, DeviceStatus, Hello, MessageType, Pong, PoseMessage, Ready, Vibration,
    VideoFrame,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Hello(Hello),
    Config(Config),
    Ready(Ready),
    Bye(Bye),
    Ping,
    Pong(Pong),
    Pose(PoseMessage),
    VideoFrame(VideoFrame),
    Vibration(Vibration),
    GameSound { opus: Vec<u8> },
    MicSound { opus: Vec<u8> },
    DeviceStatus(DeviceStatus),
}

impl Message {
    pub fn message_type(&self) -> MessageType {
        match self {
            Message::Hello(_) => MessageType::Hello,
            Message::Config(_) => MessageType::Config,
            Message::Ready(_) => MessageType::Ready,
            Message::Bye(_) => MessageType::Bye,
            Message::Ping => MessageType::Ping,
            Message::Pong(_) => MessageType::Pong,
            Message::Pose(_) => MessageType::Pose,
            Message::VideoFrame(_) => MessageType::VideoFrame,
            Message::Vibration(_) => MessageType::Vibration,
            Message::GameSound { .. } => MessageType::GameSound,
            Message::MicSound { .. } => MessageType::MicSound,
            Message::DeviceStatus(_) => MessageType::DeviceStatus,
        }
    }

    pub fn body_to_bytes(&self) -> Vec<u8> {
        match self {
            Message::Hello(hello) => hello.to_bytes(),
            Message::Config(config) => config.to_bytes().to_vec(),
            Message::Ready(ready) => ready.to_bytes().to_vec(),
            Message::Bye(bye) => bye.to_bytes().to_vec(),
            Message::Ping => Vec::new(),
            Message::Pong(pong) => pong.to_bytes().to_vec(),
            Message::Pose(pose) => pose.to_bytes(),
            Message::VideoFrame(frame) => frame.to_bytes(),
            Message::Vibration(vibration) => vibration.to_bytes().to_vec(),
            Message::GameSound { opus } => opus.clone(),
            Message::MicSound { opus } => opus.clone(),
            Message::DeviceStatus(status) => status.to_bytes(),
        }
    }

    pub fn from_body(message_type: MessageType, body: &[u8]) -> Result<Message, BodyError> {
        let message = match message_type {
            MessageType::Hello => Message::Hello(Hello::from_bytes(body)?),
            MessageType::Config => Message::Config(Config::from_bytes(body)?),
            MessageType::Ready => Message::Ready(Ready::from_bytes(body)?),
            MessageType::Bye => Message::Bye(Bye::from_bytes(body)?),
            MessageType::Ping => ping_from_body(body)?,
            MessageType::Pong => Message::Pong(Pong::from_bytes(body)?),
            MessageType::Pose => Message::Pose(PoseMessage::from_bytes(body)?),
            MessageType::VideoFrame => Message::VideoFrame(VideoFrame::from_bytes(body)?),
            MessageType::Vibration => Message::Vibration(Vibration::from_bytes(body)?),
            MessageType::GameSound => Message::GameSound {
                opus: body.to_vec(),
            },
            MessageType::MicSound => Message::MicSound {
                opus: body.to_vec(),
            },
            MessageType::DeviceStatus => Message::DeviceStatus(DeviceStatus::from_bytes(body)?),
        };
        Ok(message)
    }
}

fn ping_from_body(body: &[u8]) -> Result<Message, BodyError> {
    if !body.is_empty() {
        return Err(BodyError::WrongLength);
    }
    Ok(Message::Ping)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ping_has_an_empty_body() {
        assert_eq!(Message::Ping.body_to_bytes(), Vec::<u8>::new());
        assert_eq!(
            Message::from_body(MessageType::Ping, &[]),
            Ok(Message::Ping)
        );
    }

    #[test]
    fn a_ping_with_a_body_is_refused() {
        assert_eq!(
            Message::from_body(MessageType::Ping, &[1]),
            Err(BodyError::WrongLength)
        );
    }

    #[test]
    fn sound_is_carried_as_it_is() {
        let message = Message::MicSound {
            opus: vec![1, 2, 3],
        };

        assert_eq!(message.body_to_bytes(), [1, 2, 3]);
        assert_eq!(
            Message::from_body(MessageType::MicSound, &[1, 2, 3]),
            Ok(message)
        );
    }

    #[test]
    fn a_body_error_comes_through() {
        assert_eq!(
            Message::from_body(MessageType::Pong, &[1, 2, 3]),
            Err(BodyError::WrongLength)
        );
    }
}
