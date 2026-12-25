use crate::{BodyError, HEADER_SIZE, Header, HeaderError, Message, MessageType};

#[derive(Debug, Clone, PartialEq)]
pub struct Received {
    pub counter: u32,
    pub timestamp_nanos: u64,
    pub message: Message,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketError {
    Header(HeaderError),
    Body(BodyError),
    WrongLength,
    TotalChunksChanged,
}

struct Unfinished {
    message_type: MessageType,
    counter: u32,
    chunks: Vec<Option<Vec<u8>>>,
}

pub struct Assembler {
    unfinished: Vec<Unfinished>,
    dropped_incomplete: u64,
}

impl Assembler {
    pub fn new() -> Assembler {
        Assembler {
            unfinished: Vec::new(),
            dropped_incomplete: 0,
        }
    }

    pub fn dropped_incomplete(&self) -> u64 {
        self.dropped_incomplete
    }

    pub fn forget_unfinished(&mut self) {
        self.unfinished.clear();
    }

    pub fn add_packet(&mut self, packet: &[u8]) -> Result<Option<Received>, PacketError> {
        let header = match Header::from_bytes(packet) {
            Ok(header) => header,
            Err(error) => return Err(PacketError::Header(error)),
        };
        let payload = &packet[HEADER_SIZE..];
        if payload.len() != usize::from(header.payload_length) {
            return Err(PacketError::WrongLength);
        }
        if header.total_chunks == 1 {
            return decode(&header, payload);
        }
        self.add_chunk(&header, payload)
    }

    fn add_chunk(
        &mut self,
        header: &Header,
        payload: &[u8],
    ) -> Result<Option<Received>, PacketError> {
        let Some(position) = self.find_or_start(header) else {
            return Ok(None);
        };
        let unfinished = &mut self.unfinished[position];
        if unfinished.chunks.len() != usize::from(header.total_chunks) {
            return Err(PacketError::TotalChunksChanged);
        }
        unfinished.chunks[usize::from(header.chunk_index) - 1] = Some(payload.to_vec());
        if unfinished.is_missing_chunks() {
            return Ok(None);
        }
        let finished = self.unfinished.remove(position);
        decode(header, &finished.join())
    }

    fn find_or_start(&mut self, header: &Header) -> Option<usize> {
        for (position, unfinished) in self.unfinished.iter_mut().enumerate() {
            if unfinished.message_type != header.message_type {
                continue;
            }
            if header.counter < unfinished.counter {
                return None;
            }
            if header.counter > unfinished.counter {
                *unfinished = Unfinished::start(header);
                self.dropped_incomplete += 1;
            }
            return Some(position);
        }
        self.unfinished.push(Unfinished::start(header));
        Some(self.unfinished.len() - 1)
    }
}

impl Default for Assembler {
    fn default() -> Assembler {
        Assembler::new()
    }
}

impl Unfinished {
    fn start(header: &Header) -> Unfinished {
        Unfinished {
            message_type: header.message_type,
            counter: header.counter,
            chunks: vec![None; usize::from(header.total_chunks)],
        }
    }

    fn is_missing_chunks(&self) -> bool {
        self.chunks.contains(&None)
    }

    fn join(&self) -> Vec<u8> {
        let mut body = Vec::new();
        for chunk in self.chunks.iter().flatten() {
            body.extend_from_slice(chunk);
        }
        body
    }
}

fn decode(header: &Header, body: &[u8]) -> Result<Option<Received>, PacketError> {
    let message = match header.sealed {
        true => Message::Sealed {
            message_type: header.message_type,
            sealed_body: body.to_vec(),
        },
        false => match Message::from_body(header.message_type, body) {
            Ok(message) => message,
            Err(error) => return Err(PacketError::Body(error)),
        },
    };
    Ok(Some(Received {
        counter: header.counter,
        timestamp_nanos: header.timestamp_nanos,
        message,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pong, VideoFrame, split_into_packets};
    use yume_common::Pose;

    fn video_frame(fill: u8) -> Message {
        Message::VideoFrame(VideoFrame {
            number: 0,
            head_pose: Pose::IDENTITY,
            h264: vec![fill; 3000],
        })
    }

    fn received(counter: u32, message: Message) -> Result<Option<Received>, PacketError> {
        Ok(Some(Received {
            counter,
            timestamp_nanos: 99,
            message,
        }))
    }

    #[test]
    fn a_one_packet_message_comes_out_at_once() {
        let pong = Message::Pong(Pong {
            ping_sent_nanos: 1,
            ping_arrived_nanos: 2,
        });
        let packets = split_into_packets(&pong, 5, 99).unwrap();
        let mut assembler = Assembler::new();

        assert_eq!(assembler.add_packet(&packets[0]), received(5, pong));
    }

    #[test]
    fn chunks_in_order_give_the_message_on_the_last_one() {
        let packets = split_into_packets(&video_frame(7), 5, 99).unwrap();
        let mut assembler = Assembler::new();

        assert_eq!(assembler.add_packet(&packets[0]), Ok(None));
        assert_eq!(assembler.add_packet(&packets[1]), Ok(None));
        assert_eq!(
            assembler.add_packet(&packets[2]),
            received(5, video_frame(7))
        );
    }

    #[test]
    fn chunks_in_any_order_give_the_same_message() {
        let packets = split_into_packets(&video_frame(7), 5, 99).unwrap();
        let mut assembler = Assembler::new();

        assert_eq!(assembler.add_packet(&packets[2]), Ok(None));
        assert_eq!(assembler.add_packet(&packets[0]), Ok(None));
        assert_eq!(
            assembler.add_packet(&packets[1]),
            received(5, video_frame(7))
        );
    }

    #[test]
    fn a_chunk_that_arrives_twice_does_no_harm() {
        let packets = split_into_packets(&video_frame(7), 5, 99).unwrap();
        let mut assembler = Assembler::new();

        assert_eq!(assembler.add_packet(&packets[0]), Ok(None));
        assert_eq!(assembler.add_packet(&packets[0]), Ok(None));
        assert_eq!(assembler.add_packet(&packets[1]), Ok(None));
        assert_eq!(
            assembler.add_packet(&packets[2]),
            received(5, video_frame(7))
        );
    }

    #[test]
    fn another_message_can_arrive_between_the_chunks() {
        let frame_packets = split_into_packets(&video_frame(7), 5, 99).unwrap();
        let ping_packets = split_into_packets(&Message::Ping, 6, 99).unwrap();
        let mut assembler = Assembler::new();

        assert_eq!(assembler.add_packet(&frame_packets[0]), Ok(None));
        assert_eq!(
            assembler.add_packet(&ping_packets[0]),
            received(6, Message::Ping)
        );
        assert_eq!(assembler.add_packet(&frame_packets[1]), Ok(None));
        assert_eq!(
            assembler.add_packet(&frame_packets[2]),
            received(5, video_frame(7))
        );
    }

    #[test]
    fn a_newer_frame_drops_an_older_one_that_is_still_incomplete() {
        let older = split_into_packets(&video_frame(7), 5, 99).unwrap();
        let newer = split_into_packets(&video_frame(8), 6, 99).unwrap();
        let mut assembler = Assembler::new();

        assert_eq!(assembler.add_packet(&older[0]), Ok(None));
        assert_eq!(assembler.add_packet(&older[1]), Ok(None));
        assert_eq!(assembler.add_packet(&newer[0]), Ok(None));
        assert_eq!(assembler.add_packet(&older[2]), Ok(None));
        assert_eq!(assembler.add_packet(&newer[1]), Ok(None));
        assert_eq!(assembler.add_packet(&newer[2]), received(6, video_frame(8)));
        assert_eq!(assembler.dropped_incomplete(), 1);
    }

    #[test]
    fn after_forgetting_a_message_with_a_lower_counter_is_accepted() {
        let before = split_into_packets(&video_frame(7), 500, 99).unwrap();
        let after = split_into_packets(&video_frame(8), 1, 99).unwrap();
        let mut assembler = Assembler::new();

        assert_eq!(assembler.add_packet(&before[0]), Ok(None));
        assembler.forget_unfinished();
        assert_eq!(assembler.add_packet(&after[0]), Ok(None));
        assert_eq!(assembler.add_packet(&after[1]), Ok(None));
        assert_eq!(assembler.add_packet(&after[2]), received(1, video_frame(8)));
    }

    #[test]
    fn a_bad_header_is_reported() {
        let mut assembler = Assembler::new();

        assert_eq!(
            assembler.add_packet(&[1, 2, 3]),
            Err(PacketError::Header(HeaderError::TooShort))
        );
    }

    #[test]
    fn a_packet_whose_length_does_not_match_its_header_is_refused() {
        let mut packet = split_into_packets(&video_frame(7), 5, 99)
            .unwrap()
            .remove(0);
        packet.pop();
        let mut assembler = Assembler::new();

        assert_eq!(assembler.add_packet(&packet), Err(PacketError::WrongLength));
    }

    #[test]
    fn a_bad_body_is_reported() {
        let mut packet = split_into_packets(&Message::Ping, 5, 99).unwrap().remove(0);
        packet[5] = MessageType::Pong.to_byte();
        let mut assembler = Assembler::new();

        assert_eq!(
            assembler.add_packet(&packet),
            Err(PacketError::Body(BodyError::WrongLength))
        );
    }

    #[test]
    fn chunks_that_disagree_about_the_total_are_refused() {
        let mut packets = split_into_packets(&video_frame(7), 5, 99).unwrap();
        packets[1][16] = 4;
        let mut assembler = Assembler::new();

        assert_eq!(assembler.add_packet(&packets[0]), Ok(None));
        assert_eq!(
            assembler.add_packet(&packets[1]),
            Err(PacketError::TotalChunksChanged)
        );
    }
}
