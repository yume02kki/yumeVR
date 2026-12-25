use crate::{HEADER_SIZE, Header, MAX_PAYLOAD_SIZE, Message};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageTooLong;

pub fn split_into_packets(
    message: &Message,
    counter: u32,
    timestamp_nanos: u64,
) -> Result<Vec<Vec<u8>>, MessageTooLong> {
    let body = message.body_to_bytes();
    let Ok(total_chunks) = u16::try_from(count_chunks(body.len())) else {
        return Err(MessageTooLong);
    };
    let mut packets = Vec::new();
    for chunk_index in 1..=total_chunks {
        let payload = chunk_of(&body, chunk_index);
        let header = Header {
            counter,
            message_type: message.message_type(),
            sealed: message.is_sealed(),
            timestamp_nanos,
            chunk_index,
            total_chunks,
            payload_length: payload.len() as u16,
        };
        packets.push(build_packet(&header, payload));
    }
    Ok(packets)
}

fn count_chunks(body_length: usize) -> usize {
    if body_length == 0 {
        return 1;
    }
    body_length.div_ceil(MAX_PAYLOAD_SIZE)
}

fn chunk_of(body: &[u8], chunk_index: u16) -> &[u8] {
    let start = (usize::from(chunk_index) - 1) * MAX_PAYLOAD_SIZE;
    let end = (start + MAX_PAYLOAD_SIZE).min(body.len());
    &body[start..end]
}

fn build_packet(header: &Header, payload: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(HEADER_SIZE + payload.len());
    packet.extend_from_slice(&header.to_bytes());
    packet.extend_from_slice(payload);
    packet
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MessageType, VideoFrame};
    use yume_common::Pose;

    fn video_frame_with_body_of(body_length: usize) -> Message {
        Message::VideoFrame(VideoFrame {
            number: 0,
            head_pose: Pose::IDENTITY,
            h264: vec![7; body_length - 32],
        })
    }

    #[test]
    fn a_small_message_is_chunk_one_of_one() {
        let packets = split_into_packets(&Message::Ping, 5, 99).unwrap();

        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].len(), HEADER_SIZE);
        let header = Header::from_bytes(&packets[0]).unwrap();
        assert_eq!(header.counter, 5);
        assert_eq!(header.message_type, MessageType::Ping);
        assert_eq!(header.timestamp_nanos, 99);
        assert_eq!(header.chunk_index, 1);
        assert_eq!(header.total_chunks, 1);
        assert_eq!(header.payload_length, 0);
    }

    #[test]
    fn a_body_that_just_fits_stays_in_one_packet() {
        let packets = split_into_packets(&video_frame_with_body_of(1380), 1, 0).unwrap();

        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].len(), 1400);
    }

    #[test]
    fn one_byte_more_needs_a_second_packet() {
        let packets = split_into_packets(&video_frame_with_body_of(1381), 1, 0).unwrap();

        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].len(), 1400);
        assert_eq!(packets[1].len(), HEADER_SIZE + 1);
    }

    #[test]
    fn every_chunk_carries_the_same_counter_and_its_own_index() {
        let packets = split_into_packets(&video_frame_with_body_of(3000), 42, 0).unwrap();

        assert_eq!(packets.len(), 3);
        for (position, packet) in packets.iter().enumerate() {
            let header = Header::from_bytes(packet).unwrap();
            assert_eq!(header.counter, 42);
            assert_eq!(usize::from(header.chunk_index), position + 1);
            assert_eq!(header.total_chunks, 3);
        }
    }

    #[test]
    fn a_message_that_needs_too_many_chunks_is_refused() {
        let too_long = video_frame_with_body_of(65_535 * 1380 + 1);

        assert_eq!(split_into_packets(&too_long, 1, 0), Err(MessageTooLong));
    }
}
