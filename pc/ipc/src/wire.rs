use crate::game::{
    Buzz, FrameLayer, FrameView, GameFrame, Hand, LayerAlpha, LayerPlace,
    MOST_IMAGES_IN_A_SWAPCHAIN, MOST_VIEWS_IN_A_FRAME, SeenBy, Side, SwapchainInfo, Tracking,
};
use yume_common::{
    ControllerState, Eye, Pose, Position, Rotation, TRACKER_COUNT, TrackerPoses, TrackerRole,
};

pub(crate) const REQUEST_SIZE: usize = 128;
pub(crate) const TRACKING_ANSWER_SIZE: usize =
    (3 + TRACKER_COUNT) * TRACKED_POSE_SIZE + 2 * INPUT_SIZE + EYE_DISTANCE_SIZE + 1;

const POSE_SIZE: usize = 28;
const EYE_DISTANCE_SIZE: usize = 4;
const TRACKED_POSE_SIZE: usize = 1 + POSE_SIZE;
const INPUT_SIZE: usize = 20;
const TRACKING: u8 = 1;
const SWAPCHAIN_CREATED: u8 = 2;
const SWAPCHAIN_DESTROYED: u8 = 3;
const FRAME_ENDED: u8 = 4;
const VIBRATION: u8 = 5;
const LAYER_ADDED: u8 = 6;
const OPAQUE: u8 = 0;
const PREMULTIPLIED: u8 = 1;
const STRAIGHT: u8 = 2;
const WHOLE_EYE: u8 = 0;
const QUAD: u8 = 1;
const BOTH_EYES: u8 = 0;
const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const PRIMARY_BIT: u8 = 1;
const SECONDARY_BIT: u8 = 2;
const MENU_BIT: u8 = 4;
const STICK_CLICK_BIT: u8 = 8;
const PRIMARY_TOUCH_BIT: u8 = 1;
const SECONDARY_TOUCH_BIT: u8 = 2;
const STICK_TOUCH_BIT: u8 = 4;
const TRIGGER_TOUCH_BIT: u8 = 8;
const THUMB_REST_TOUCH_BIT: u8 = 16;
const TRACKED: u8 = 1;
const NOT_TRACKED: u8 = 0;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Request {
    Tracking,
    Vibration(Buzz),
    SwapchainCreated {
        info: SwapchainInfo,
        image_count: usize,
    },
    SwapchainDestroyed {
        handle: u64,
    },
    LayerAdded(FrameLayer),
    FrameEnded(GameFrame),
}

struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    fn put(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    fn put_tracked_pose(&mut self, pose: Option<Pose>) {
        match pose {
            Some(pose) => {
                self.put(&[TRACKED]);
                self.put(&pose_bytes(pose));
            }
            None => self.put(&[NOT_TRACKED; TRACKED_POSE_SIZE]),
        }
    }

    fn put_view(&mut self, view: &FrameView) {
        self.put(&view.swapchain.to_le_bytes());
        let numbers = [
            view.image,
            view.layer,
            view.x,
            view.y,
            view.width,
            view.height,
        ];
        for number in numbers {
            self.put(&number.to_le_bytes());
        }
    }

    fn put_layer(&mut self, layer: &FrameLayer) {
        let alpha = match layer.alpha {
            LayerAlpha::Opaque => OPAQUE,
            LayerAlpha::Premultiplied => PREMULTIPLIED,
            LayerAlpha::Straight => STRAIGHT,
        };
        self.put(&[alpha]);
        self.put_view(&layer.view);
        match layer.place {
            LayerPlace::WholeEye(eye) => self.put(&[WHOLE_EYE, eye_byte(eye)]),
            LayerPlace::Quad {
                seen_from_the_head,
                width,
                height,
                seen_by,
            } => {
                let eyes = match seen_by {
                    SeenBy::BothEyes => BOTH_EYES,
                    SeenBy::OneEye(eye) => eye_byte(eye),
                };
                self.put(&[QUAD, eyes]);
                self.put(&pose_bytes(seen_from_the_head));
                self.put(&width.to_le_bytes());
                self.put(&height.to_le_bytes());
            }
        }
    }

    fn put_input(&mut self, input: &ControllerState) {
        let mut buttons = 0;
        if input.primary_button {
            buttons |= PRIMARY_BIT;
        }
        if input.secondary_button {
            buttons |= SECONDARY_BIT;
        }
        if input.menu_button {
            buttons |= MENU_BIT;
        }
        if input.stick_click {
            buttons |= STICK_CLICK_BIT;
        }
        let each_touch = [
            (input.primary_touch, PRIMARY_TOUCH_BIT),
            (input.secondary_touch, SECONDARY_TOUCH_BIT),
            (input.stick_touch, STICK_TOUCH_BIT),
            (input.trigger_touch, TRIGGER_TOUCH_BIT),
            (input.thumb_rest_touch, THUMB_REST_TOUCH_BIT),
        ];
        let mut touches = 0;
        for (is_touched, bit) in each_touch {
            if is_touched {
                touches |= bit;
            }
        }
        self.put(&[buttons, touches, 0, 0]);
        for number in [input.trigger, input.grip, input.stick_x, input.stick_y] {
            self.put(&number.to_le_bytes());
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

    fn u16(&mut self) -> u16 {
        let mut number = [0; 2];
        number.copy_from_slice(self.take(2));
        u16::from_le_bytes(number)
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

    fn input(&mut self) -> ControllerState {
        let buttons = self.u8();
        let touches = self.u8();
        self.take(2);
        ControllerState {
            primary_button: buttons & PRIMARY_BIT != 0,
            secondary_button: buttons & SECONDARY_BIT != 0,
            menu_button: buttons & MENU_BIT != 0,
            stick_click: buttons & STICK_CLICK_BIT != 0,
            primary_touch: touches & PRIMARY_TOUCH_BIT != 0,
            secondary_touch: touches & SECONDARY_TOUCH_BIT != 0,
            stick_touch: touches & STICK_TOUCH_BIT != 0,
            trigger_touch: touches & TRIGGER_TOUCH_BIT != 0,
            thumb_rest_touch: touches & THUMB_REST_TOUCH_BIT != 0,
            trigger: self.f32(),
            grip: self.f32(),
            stick_x: self.f32(),
            stick_y: self.f32(),
        }
    }

    fn view(&mut self) -> FrameView {
        FrameView {
            swapchain: self.u64(),
            image: self.u32(),
            layer: self.u32(),
            x: self.u32(),
            y: self.u32(),
            width: self.u32(),
            height: self.u32(),
        }
    }

    fn layer(&mut self) -> Option<FrameLayer> {
        let alpha = match self.u8() {
            OPAQUE => LayerAlpha::Opaque,
            PREMULTIPLIED => LayerAlpha::Premultiplied,
            STRAIGHT => LayerAlpha::Straight,
            _ => return None,
        };
        let view = self.view();
        let kind = self.u8();
        let eyes = self.u8();
        let place = match kind {
            WHOLE_EYE => LayerPlace::WholeEye(eye_from(eyes)?),
            QUAD => {
                let seen_by = match eyes {
                    BOTH_EYES => SeenBy::BothEyes,
                    one => SeenBy::OneEye(eye_from(one)?),
                };
                LayerPlace::Quad {
                    seen_from_the_head: self.pose(),
                    width: self.f32(),
                    height: self.f32(),
                    seen_by,
                }
            }
            _ => return None,
        };
        Some(FrameLayer { view, alpha, place })
    }

    fn tracked_pose(&mut self) -> Option<Option<Pose>> {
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

fn eye_byte(eye: Eye) -> u8 {
    match eye {
        Eye::Left => LEFT,
        Eye::Right => RIGHT,
    }
}

fn eye_from(byte: u8) -> Option<Eye> {
    match byte {
        LEFT => Some(Eye::Left),
        RIGHT => Some(Eye::Right),
        _ => None,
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
    let mut writer = Writer { bytes: Vec::new() };
    match request {
        Request::Tracking => writer.put(&[TRACKING]),
        Request::Vibration(buzz) => {
            let side = match buzz.side {
                Side::Left => LEFT,
                Side::Right => RIGHT,
            };
            writer.put(&[VIBRATION, side]);
            writer.put(&buzz.strength.to_le_bytes());
            writer.put(&buzz.length_millis.to_le_bytes());
        }
        Request::SwapchainCreated { info, image_count } => {
            if *image_count == 0 || *image_count > MOST_IMAGES_IN_A_SWAPCHAIN {
                return None;
            }
            writer.put(&[SWAPCHAIN_CREATED, *image_count as u8]);
            writer.put(&info.handle.to_le_bytes());
            writer.put(&info.width.to_le_bytes());
            writer.put(&info.height.to_le_bytes());
            writer.put(&info.layers.to_le_bytes());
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
            writer.put_tracked_pose(frame.head);
            for view in &frame.views {
                writer.put_view(view);
            }
        }
        Request::LayerAdded(layer) => {
            writer.put(&[LAYER_ADDED]);
            writer.put_layer(layer);
        }
    }
    let mut bytes = [0; REQUEST_SIZE];
    bytes[..writer.bytes.len()].copy_from_slice(&writer.bytes);
    Some(bytes)
}

pub(crate) fn read_request(bytes: &[u8; REQUEST_SIZE]) -> Option<Request> {
    let mut reader = Reader { bytes, used: 0 };
    match reader.u8() {
        TRACKING => Some(Request::Tracking),
        VIBRATION => {
            let side = match reader.u8() {
                LEFT => Side::Left,
                RIGHT => Side::Right,
                _ => return None,
            };
            let strength = reader.f32();
            let length_millis = reader.u16();
            Some(Request::Vibration(Buzz {
                side,
                strength,
                length_millis,
            }))
        }
        SWAPCHAIN_CREATED => {
            let image_count = reader.u8() as usize;
            if image_count == 0 || image_count > MOST_IMAGES_IN_A_SWAPCHAIN {
                return None;
            }
            let info = SwapchainInfo {
                handle: reader.u64(),
                width: reader.u32(),
                height: reader.u32(),
                layers: reader.u32(),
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
            let head = reader.tracked_pose()?;
            let mut views = Vec::new();
            for _ in 0..view_count {
                views.push(reader.view());
            }
            let layers = Vec::new();
            Some(Request::FrameEnded(GameFrame {
                head,
                views,
                layers,
            }))
        }
        LAYER_ADDED => Some(Request::LayerAdded(reader.layer()?)),
        _ => None,
    }
}

pub(crate) fn tracking_answer(tracking: &Tracking) -> [u8; TRACKING_ANSWER_SIZE] {
    let mut writer = Writer { bytes: Vec::new() };
    writer.put_tracked_pose(tracking.head);
    writer.put_tracked_pose(tracking.left.pose);
    writer.put_tracked_pose(tracking.right.pose);
    writer.put_input(&tracking.left.input);
    writer.put_input(&tracking.right.input);
    for role in TrackerRole::ALL {
        writer.put_tracked_pose(tracking.trackers.of(role));
    }
    writer.put(&tracking.eye_distance.to_le_bytes());
    writer.put(&[tracking.game_should_stop as u8]);
    let mut bytes = [0; TRACKING_ANSWER_SIZE];
    bytes.copy_from_slice(&writer.bytes);
    bytes
}

pub(crate) fn read_tracking_answer(bytes: &[u8; TRACKING_ANSWER_SIZE]) -> Option<Tracking> {
    let mut reader = Reader { bytes, used: 0 };
    let head = reader.tracked_pose()?;
    let left_pose = reader.tracked_pose()?;
    let right_pose = reader.tracked_pose()?;
    let left_input = reader.input();
    let right_input = reader.input();
    let mut trackers = TrackerPoses::NONE;
    for role in TrackerRole::ALL {
        trackers.set(role, reader.tracked_pose()?);
    }
    let eye_distance = reader.f32();
    let game_should_stop = reader.u8() != 0;
    Some(Tracking {
        trackers,
        eye_distance,
        game_should_stop,
        head,
        left: Hand {
            pose: left_pose,
            input: left_input,
        },
        right: Hand {
            pose: right_pose,
            input: right_input,
        },
    })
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
        layers: 2,
        vulkan_format: 43,
        memory_size: 14_069_760,
        memory_type: 3,
    };

    fn view_of(swapchain: u64) -> FrameView {
        FrameView {
            swapchain,
            image: 2,
            layer: 1,
            x: 0,
            y: 0,
            width: 1832,
            height: 1920,
        }
    }

    fn round_trip(request: &Request) -> Option<Request> {
        read_request(&write_request(request).unwrap())
    }

    const PRESSED: ControllerState = ControllerState {
        primary_button: true,
        secondary_button: false,
        menu_button: true,
        stick_click: false,
        primary_touch: true,
        secondary_touch: false,
        stick_touch: true,
        trigger_touch: false,
        thumb_rest_touch: true,
        trigger: 0.75,
        grip: 0.25,
        stick_x: -0.5,
        stick_y: 1.0,
    };

    fn waist_only() -> TrackerPoses {
        let mut trackers = TrackerPoses::NONE;
        trackers.set(TrackerRole::Waist, Some(SAMPLE));
        trackers
    }

    #[test]
    fn tracking_with_everything_round_trips() {
        let tracking = Tracking {
            head: Some(SAMPLE),
            left: Hand {
                pose: Some(Pose::IDENTITY),
                input: PRESSED,
            },
            right: Hand {
                pose: None,
                input: ControllerState::RELEASED,
            },
            trackers: waist_only(),
            eye_distance: 0.052,
            game_should_stop: true,
        };

        let bytes = tracking_answer(&tracking);

        assert_eq!(read_tracking_answer(&bytes), Some(tracking));
    }

    #[test]
    fn tracking_of_nothing_is_all_zeros_but_the_eye_distance() {
        let bytes = tracking_answer(&Tracking::NOTHING);
        let eye_distance_at = TRACKING_ANSWER_SIZE - 1 - EYE_DISTANCE_SIZE;

        assert_eq!(
            bytes[..eye_distance_at],
            [0; TRACKING_ANSWER_SIZE][..eye_distance_at]
        );
        assert_eq!(bytes[TRACKING_ANSWER_SIZE - 1], 0);
        assert_eq!(read_tracking_answer(&bytes), Some(Tracking::NOTHING));
    }

    #[test]
    fn an_answer_with_an_unknown_tracked_byte_is_refused() {
        let mut bytes = tracking_answer(&Tracking::head_only(Some(SAMPLE)));
        bytes[0] = 7;

        assert_eq!(read_tracking_answer(&bytes), None);
    }

    #[test]
    fn each_button_has_its_own_bit() {
        let mut only_stick_click = ControllerState::RELEASED;
        only_stick_click.stick_click = true;
        let mut tracking = Tracking::NOTHING;
        tracking.right.input = only_stick_click;

        let answer = read_tracking_answer(&tracking_answer(&tracking)).unwrap();

        assert_eq!(answer.right.input, only_stick_click);
        assert_eq!(answer.left.input, ControllerState::RELEASED);
    }

    #[test]
    fn every_request_round_trips() {
        let requests = [
            Request::Tracking,
            Request::Vibration(Buzz {
                side: Side::Right,
                strength: 0.5,
                length_millis: 300,
            }),
            Request::SwapchainCreated {
                info: INFO,
                image_count: 3,
            },
            Request::SwapchainDestroyed { handle: 7 },
            Request::FrameEnded(GameFrame {
                head: Some(SAMPLE),
                views: vec![view_of(7), view_of(8)],
                layers: Vec::new(),
            }),
            Request::FrameEnded(GameFrame {
                head: None,
                views: Vec::new(),
                layers: Vec::new(),
            }),
        ];

        for request in requests {
            assert_eq!(round_trip(&request), Some(request));
        }
    }

    fn layer_placed(place: LayerPlace, alpha: LayerAlpha) -> FrameLayer {
        FrameLayer {
            view: view_of(4),
            alpha,
            place,
        }
    }

    #[test]
    fn every_kind_of_layer_survives_the_trip() {
        let mut seen_from_the_head = Pose::IDENTITY;
        seen_from_the_head.position.z = -2.0;
        let quad_for = |seen_by| LayerPlace::Quad {
            seen_from_the_head,
            width: 1.5,
            height: 0.75,
            seen_by,
        };
        let layers = [
            layer_placed(LayerPlace::WholeEye(Eye::Left), LayerAlpha::Opaque),
            layer_placed(LayerPlace::WholeEye(Eye::Right), LayerAlpha::Premultiplied),
            layer_placed(quad_for(SeenBy::BothEyes), LayerAlpha::Straight),
            layer_placed(quad_for(SeenBy::OneEye(Eye::Left)), LayerAlpha::Opaque),
            layer_placed(quad_for(SeenBy::OneEye(Eye::Right)), LayerAlpha::Opaque),
        ];

        for layer in layers {
            let request = Request::LayerAdded(layer);
            assert_eq!(round_trip(&request), Some(request));
        }
    }

    #[test]
    fn a_layer_with_an_unknown_eye_or_alpha_is_refused() {
        let layer = layer_placed(LayerPlace::WholeEye(Eye::Left), LayerAlpha::Opaque);
        let good = write_request(&Request::LayerAdded(layer)).unwrap();

        let mut bad_alpha = good;
        bad_alpha[1] = 9;
        let mut bad_eye = good;
        bad_eye[35] = 9;

        assert_eq!(read_request(&bad_alpha), None);
        assert_eq!(read_request(&bad_eye), None);
    }

    #[test]
    fn a_request_of_an_unknown_kind_is_refused() {
        let mut bytes = write_request(&Request::Tracking).unwrap();
        bytes[0] = 99;

        assert_eq!(read_request(&bytes), None);
    }

    #[test]
    fn a_vibration_for_an_unknown_hand_is_refused() {
        let buzz = Buzz {
            side: Side::Left,
            strength: 1.0,
            length_millis: 20,
        };
        let mut bytes = write_request(&Request::Vibration(buzz)).unwrap();
        bytes[1] = 9;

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
            layers: Vec::new(),
        });
        let mut bytes = write_request(&Request::FrameEnded(GameFrame {
            head: None,
            views: Vec::new(),
            layers: Vec::new(),
        }))
        .unwrap();
        bytes[1] = 3;

        assert_eq!(write_request(&request), None);
        assert_eq!(read_request(&bytes), None);
    }
}
