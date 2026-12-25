use crate::game::{
    FrameView, GameFrame, MOST_IMAGES_IN_A_SWAPCHAIN, MOST_VIEWS_IN_A_FRAME, SwapchainInfo,
};
use yume_common::{Pose, Position, Rotation};

pub(crate) const REQUEST_SIZE: usize = 128;
pub(crate) const HEAD_POSE_ANSWER_SIZE: usize = 1 + POSE_SIZE;

const POSE_SIZE: usize = 28;
const HEAD_POSE: u8 = 1;
const SWAPCHAIN_CREATED: u8 = 2;
const SWAPCHAIN_DESTROYED: u8 = 3;
const FRAME_ENDED: u8 = 4;
const TRACKED: u8 = 1;
const NOT_TRACKED: u8 = 0;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Request {
    HeadPose,
    SwapchainCreated {
        info: SwapchainInfo,
        image_count: usize,
    },
    SwapchainDestroyed {
        handle: u64,
    },
    FrameEnded(GameFrame),
}

struct Writer {
    bytes: [u8; REQUEST_SIZE],
    used: usize,
}

impl Writer {
    fn put(&mut self, bytes: &[u8]) {
        self.bytes[self.used..self.used + bytes.len()].copy_from_slice(bytes);
        self.used += bytes.len();
    }

    fn put_head(&mut self, head: Option<Pose>) {
        match head {
            Some(pose) => {
                self.put(&[TRACKED]);
                self.put(&pose_bytes(pose));
            }
            None => self.put(&[NOT_TRACKED; 1 + POSE_SIZE]),
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    used: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> &[u8] {
        let taken = &self.bytes[self.used..self.used + count];
        self.used += count;
        taken
    }

    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }

    fn u32(&mut self) -> u32 {
        let mut number = [0; 4];
        number.copy_from_slice(self.take(4));
        u32::from_le_bytes(number)
    }

    fn u64(&mut self) -> u64 {
        let mut number = [0; 8];
        number.copy_from_slice(self.take(8));
        u64::from_le_bytes(number)
    }

    fn f32(&mut self) -> f32 {
        let mut number = [0; 4];
        number.copy_from_slice(self.take(4));
        f32::from_le_bytes(number)
    }

    fn head(&mut self) -> Option<Option<Pose>> {
        let tracked = self.u8();
        let pose = self.pose();
        match tracked {
            TRACKED => Some(Some(pose)),
            NOT_TRACKED => Some(None),
            _ => None,
        }
    }

    fn pose(&mut self) -> Pose {
        Pose {
            position: Position {
                x: self.f32(),
                y: self.f32(),
                z: self.f32(),
            },
            rotation: Rotation {
                x: self.f32(),
                y: self.f32(),
                z: self.f32(),
                w: self.f32(),
            },
        }
    }
}

fn pose_bytes(pose: Pose) -> [u8; POSE_SIZE] {
    let numbers = [
        pose.position.x,
        pose.position.y,
        pose.position.z,
        pose.rotation.x,
        pose.rotation.y,
        pose.rotation.z,
        pose.rotation.w,
    ];
    let mut bytes = [0; POSE_SIZE];
    for (index, number) in numbers.iter().enumerate() {
        let start = index * 4;
        bytes[start..start + 4].copy_from_slice(&number.to_le_bytes());
    }
    bytes
}

pub(crate) fn write_request(request: &Request) -> Option<[u8; REQUEST_SIZE]> {
    let mut writer = Writer {
        bytes: [0; REQUEST_SIZE],
        used: 0,
    };
    match request {
        Request::HeadPose => writer.put(&[HEAD_POSE]),
        Request::SwapchainCreated { info, image_count } => {
            if *image_count == 0 || *image_count > MOST_IMAGES_IN_A_SWAPCHAIN {
                return None;
            }
            writer.put(&[SWAPCHAIN_CREATED, *image_count as u8]);
            writer.put(&info.handle.to_le_bytes());
            writer.put(&info.width.to_le_bytes());
            writer.put(&info.height.to_le_bytes());
            writer.put(&info.vulkan_format.to_le_bytes());
            writer.put(&info.memory_size.to_le_bytes());
            writer.put(&info.memory_type.to_le_bytes());
        }
        Request::SwapchainDestroyed { handle } => {
            writer.put(&[SWAPCHAIN_DESTROYED]);
            writer.put(&handle.to_le_bytes());
        }
        Request::FrameEnded(frame) => {
            if frame.views.len() > MOST_VIEWS_IN_A_FRAME {
                return None;
            }
            writer.put(&[FRAME_ENDED, frame.views.len() as u8]);
            writer.put_head(frame.head);
            for view in &frame.views {
                writer.put(&view.swapchain.to_le_bytes());
                let numbers = [view.image, view.x, view.y, view.width, view.height];
                for number in numbers {
                    writer.put(&number.to_le_bytes());
                }
            }
        }
    }
    Some(writer.bytes)
}

pub(crate) fn read_request(bytes: &[u8; REQUEST_SIZE]) -> Option<Request> {
    let mut reader = Reader { bytes, used: 0 };
    match reader.u8() {
        HEAD_POSE => Some(Request::HeadPose),
        SWAPCHAIN_CREATED => {
            let image_count = reader.u8() as usize;
            if image_count == 0 || image_count > MOST_IMAGES_IN_A_SWAPCHAIN {
                return None;
            }
            let info = SwapchainInfo {
                handle: reader.u64(),
                width: reader.u32(),
                height: reader.u32(),
                vulkan_format: reader.u32(),
                memory_size: reader.u64(),
                memory_type: reader.u32(),
            };
            Some(Request::SwapchainCreated { info, image_count })
        }
        SWAPCHAIN_DESTROYED => Some(Request::SwapchainDestroyed {
            handle: reader.u64(),
        }),
        FRAME_ENDED => {
            let view_count = reader.u8() as usize;
            if view_count > MOST_VIEWS_IN_A_FRAME {
                return None;
            }
            let head = reader.head()?;
            let mut views = Vec::new();
            for _ in 0..view_count {
                views.push(FrameView {
                    swapchain: reader.u64(),
                    image: reader.u32(),
                    x: reader.u32(),
                    y: reader.u32(),
                    width: reader.u32(),
                    height: reader.u32(),
                });
            }
            Some(Request::FrameEnded(GameFrame { head, views }))
        }
        _ => None,
    }
}

pub(crate) fn head_pose_answer(head: Option<Pose>) -> [u8; HEAD_POSE_ANSWER_SIZE] {
    let mut bytes = [0; HEAD_POSE_ANSWER_SIZE];
    if let Some(pose) = head {
        bytes[0] = TRACKED;
        bytes[1..].copy_from_slice(&pose_bytes(pose));
    }
    bytes
}

pub(crate) fn read_head_pose_answer(bytes: &[u8; HEAD_POSE_ANSWER_SIZE]) -> Option<Option<Pose>> {
    let mut reader = Reader { bytes, used: 0 };
    reader.head()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: Pose = Pose {
        position: Position {
            x: 0.5,
            y: 1.6,
            z: -0.25,
        },
        rotation: Rotation {
            x: 0.0,
            y: 0.6,
            z: 0.0,
            w: 0.8,
        },
    };

    const INFO: SwapchainInfo = SwapchainInfo {
        handle: 7,
        width: 1832,
        height: 1920,
        vulkan_format: 43,
        memory_size: 14_069_760,
        memory_type: 3,
    };

    fn view_of(swapchain: u64) -> FrameView {
        FrameView {
            swapchain,
            image: 2,
            x: 0,
            y: 0,
            width: 1832,
            height: 1920,
        }
    }

    fn round_trip(request: &Request) -> Option<Request> {
        read_request(&write_request(request).unwrap())
    }

    #[test]
    fn a_tracked_head_round_trips() {
        let bytes = head_pose_answer(Some(SAMPLE));

        assert_eq!(bytes[0], 1);
        assert_eq!(read_head_pose_answer(&bytes), Some(Some(SAMPLE)));
    }

    #[test]
    fn a_head_that_is_not_tracked_round_trips() {
        let bytes = head_pose_answer(None);

        assert_eq!(bytes, [0; HEAD_POSE_ANSWER_SIZE]);
        assert_eq!(read_head_pose_answer(&bytes), Some(None));
    }

    #[test]
    fn an_answer_that_starts_with_an_unknown_byte_is_refused() {
        let mut bytes = head_pose_answer(Some(SAMPLE));
        bytes[0] = 7;

        assert_eq!(read_head_pose_answer(&bytes), None);
    }

    #[test]
    fn every_request_round_trips() {
        let requests = [
            Request::HeadPose,
            Request::SwapchainCreated {
                info: INFO,
                image_count: 3,
            },
            Request::SwapchainDestroyed { handle: 7 },
            Request::FrameEnded(GameFrame {
                head: Some(SAMPLE),
                views: vec![view_of(7), view_of(8)],
            }),
            Request::FrameEnded(GameFrame {
                head: None,
                views: Vec::new(),
            }),
        ];

        for request in requests {
            assert_eq!(round_trip(&request), Some(request));
        }
    }

    #[test]
    fn a_request_of_an_unknown_kind_is_refused() {
        let mut bytes = write_request(&Request::HeadPose).unwrap();
        bytes[0] = 99;

        assert_eq!(read_request(&bytes), None);
    }

    #[test]
    fn a_swapchain_needs_between_one_and_eight_images() {
        for image_count in [0, MOST_IMAGES_IN_A_SWAPCHAIN + 1] {
            let request = Request::SwapchainCreated {
                info: INFO,
                image_count,
            };

            assert_eq!(write_request(&request), None);
        }
    }

    #[test]
    fn a_frame_with_too_many_views_is_refused() {
        let request = Request::FrameEnded(GameFrame {
            head: None,
            views: vec![view_of(1), view_of(2), view_of(3)],
        });
        let mut bytes = write_request(&Request::FrameEnded(GameFrame {
            head: None,
            views: Vec::new(),
        }))
        .unwrap();
        bytes[1] = 3;

        assert_eq!(write_request(&request), None);
        assert_eq!(read_request(&bytes), None);
    }
}
