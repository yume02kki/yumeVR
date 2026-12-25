use crate::canvas::Canvas;
use crate::look;
use crate::matrix::Matrix;
use crate::page::{self, Facts, Page, Press};
use crate::words::Fonts;
use yume_common::{ControllerState, Eye, FieldOfView, Pose, Position, Rotation, field_of_view};

const TRIGGER_PULLED: f32 = 0.5;
const NEAREST_DRAWN: f32 = 0.05;
const RAY_WIDTH: f32 = 0.004;
/// How long a hand's ray is while it points past the menu, in metres.
const RAY_LENGTH_PAST_THE_MENU: f32 = 1.5;
const RAY_SHOWS_PAST_THE_MENU: f32 = 0.35;
/// A hand is drawn as a short bar: this far behind and ahead of where it is held, and this wide.
const HAND_STARTS: f32 = -0.03;
const HAND_ENDS: f32 = 0.09;
const HAND_WIDTH: f32 = 0.025;
const HAND_SHOWS: f32 = 0.9;
const RAY_COLOR: [f32; 4] = [0.90, 0.88, 0.82, 1.0];
const RAY_SHOWS_AT_THE_HAND: f32 = 0.8;
const RAY_SHOWS_AT_THE_MENU: f32 = 0.15;
const NO_DOT: [f32; 4] = [0.0; 4];
const DIM_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// How much of the game the dimming hides while the menu is fully open.
const DIM: f32 = 0.6;
const NANOS_TO_OPEN: f32 = 200_000_000.0;
/// The menu grows from this size and rises this far, in metres, while it opens.
const SIZE_AT_THE_START: f32 = 0.92;
const RISES_WHILE_OPENING: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hands {
    pub head: Option<Pose>,
    pub left: Option<Pose>,
    pub right: Option<Pose>,
    pub left_input: ControllerState,
    pub right_input: ControllerState,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    pub picture_from_quad: Matrix,
    pub dot: [f32; 4],
    pub color: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feel {
    Touch,
    Press,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tick {
    pub in_the_left_hand: bool,
    pub feel: Feel,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Pointer {
    x: f32,
    y: f32,
    from: Position,
    to: Position,
}

pub struct Overlay {
    fonts: Fonts,
    open: bool,
    place: Pose,
    page: Page,
    facts: Facts,
    pointed: Option<usize>,
    pointer: Option<Pointer>,
    /// The hands that are tracked, so they can be drawn while the menu hides the game's own.
    hands: Vec<Pose>,
    left_hand_points: bool,
    menu_was_down: bool,
    left_trigger_was_pulled: bool,
    right_trigger_was_pulled: bool,
    canvas: Canvas,
    picture_is_new: bool,
    tick: Option<Tick>,
    /// From 0, not there, to 1, fully open. It moves a little with every step of the clock.
    shown: f32,
    clock_nanos: Option<u64>,
}

/// Starts and stops gently, as the design sheet asks.
fn gently(shown: f32) -> f32 {
    shown * shown * (3.0 - 2.0 * shown)
}

fn point(x: f32, y: f32, z: f32) -> Position {
    Position { x, y, z }
}

fn in_front_of(head: Pose) -> Pose {
    let turn = Rotation::to_the_left(head.rotation.turn_to_the_left());
    let ahead = turn.turn(point(0.0, 0.0, -look::DISTANCE_FROM_YOU));
    let down = point(0.0, -look::BELOW_YOUR_EYES, 0.0);
    Pose {
        position: head.position.plus(ahead).plus(down),
        rotation: turn,
    }
}

fn size_in_the_room() -> (f32, f32) {
    let width = look::WIDTH as f32 * look::METRES_PER_PIXEL;
    let height = look::HEIGHT as f32 * look::METRES_PER_PIXEL;
    (width, height)
}

impl Overlay {
    pub fn new() -> Overlay {
        Overlay {
            fonts: Fonts::new(),
            open: false,
            place: Pose::IDENTITY,
            page: Page::Home,
            facts: Facts::default(),
            pointed: None,
            pointer: None,
            hands: Vec::new(),
            left_hand_points: false,
            menu_was_down: false,
            left_trigger_was_pulled: false,
            right_trigger_was_pulled: false,
            canvas: Canvas::new(look::WIDTH, look::HEIGHT),
            picture_is_new: false,
            tick: None,
            shown: 0.0,
            clock_nanos: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opening and closing take a moment. Call this with the time before asking for the quads.
    pub fn move_on(&mut self, now_nanos: u64) {
        let passed = match self.clock_nanos {
            Some(before) => now_nanos.saturating_sub(before) as f32,
            None => 0.0,
        };
        self.clock_nanos = Some(now_nanos);
        let step = passed / NANOS_TO_OPEN;
        self.shown = match self.open {
            true => (self.shown + step).min(1.0),
            false => (self.shown - step).max(0.0),
        };
    }

    pub fn close(&mut self) {
        self.open = false;
        self.pointer = None;
        self.pointed = None;
        self.hands.clear();
    }

    pub fn step(&mut self, hands: &Hands, facts: Facts) -> Vec<Press> {
        let menu_is_down = hands.left_input.menu_button || hands.right_input.menu_button;
        let menu_pressed = menu_is_down && !self.menu_was_down;
        self.menu_was_down = menu_is_down;
        let left_pulled = hands.left_input.trigger > TRIGGER_PULLED;
        let right_pulled = hands.right_input.trigger > TRIGGER_PULLED;
        let left_pressed = left_pulled && !self.left_trigger_was_pulled;
        let right_pressed = right_pulled && !self.right_trigger_was_pulled;
        self.left_trigger_was_pulled = left_pulled;
        self.right_trigger_was_pulled = right_pulled;
        if menu_pressed {
            self.open_or_close(hands.head);
        }
        if !self.open {
            return Vec::new();
        }
        if left_pressed || right_pressed {
            self.left_hand_points = left_pressed;
        }
        let pointed_before = self.pointed;
        self.point_with(hands);
        let mut presses = Vec::new();
        if (left_pressed || right_pressed)
            && let Some(place) = self.pointed
        {
            let button = page::buttons(self.page, &self.facts).swap_remove(place);
            self.tick = Some(self.tick_of(Feel::Press));
            presses.extend(self.press(button.press));
        } else if self.pointed.is_some() && self.pointed != pointed_before {
            self.tick = Some(self.tick_of(Feel::Touch));
        }
        if facts != self.facts || self.pointed != pointed_before || !presses.is_empty() {
            self.facts = facts;
            self.pointed = self.button_under_the_pointer();
            self.draw();
        }
        presses
    }

    fn tick_of(&self, feel: Feel) -> Tick {
        Tick {
            in_the_left_hand: self.left_hand_points,
            feel,
        }
    }

    /// The pointing hand feels a small tick when the pointer comes onto a button, and a bigger
    /// one when it presses one. This gives the tick out once.
    pub fn take_tick(&mut self) -> Option<Tick> {
        self.tick.take()
    }

    pub fn show_plugin(&mut self, plugin: usize) {
        self.page = Page::Plugin(plugin);
        self.pointed = self.button_under_the_pointer();
        self.draw();
    }

    pub fn show_plugins(&mut self) {
        self.page = Page::Plugins;
        self.pointed = self.button_under_the_pointer();
        self.draw();
    }

    fn open_or_close(&mut self, head: Option<Pose>) {
        if self.open {
            return self.close();
        }
        let Some(head) = head else {
            return;
        };
        self.open = true;
        self.place = in_front_of(head);
        self.page = Page::Home;
        self.draw();
    }

    fn press(&mut self, press: Press) -> Option<Press> {
        match press {
            Press::BackToTheGame => self.close(),
            Press::ShowPlugins => self.page = Page::Plugins,
            Press::ShowPlugin(plugin) => self.page = Page::Plugin(plugin),
            Press::ShowHome => self.page = Page::Home,
            Press::QuitTheGame => {
                self.close();
                return Some(Press::QuitTheGame);
            }
            other => return Some(other),
        }
        None
    }

    fn draw(&mut self) {
        page::draw(
            &mut self.canvas,
            &self.fonts,
            self.page,
            &self.facts,
            self.pointed,
        );
        self.picture_is_new = true;
    }

    fn point_with(&mut self, hands: &Hands) {
        let (first, second) = match self.left_hand_points {
            true => (hands.left, hands.right),
            false => (hands.right, hands.left),
        };
        let first_hit = first.and_then(|hand| self.where_it_points(hand));
        let second_hit = second.and_then(|hand| self.where_it_points(hand));
        self.pointer = first_hit.or(second_hit);
        self.hands = [first, second].into_iter().flatten().collect();
        self.pointed = self.button_under_the_pointer();
    }

    fn button_under_the_pointer(&self) -> Option<usize> {
        let pointer = self.pointer?;
        let buttons = page::buttons(self.page, &self.facts);
        buttons
            .iter()
            .position(|button| button.area.holds(pointer.x, pointer.y))
    }

    fn where_it_points(&self, hand: Pose) -> Option<Pointer> {
        let seen_from_the_menu = self.place.backwards();
        let from = seen_from_the_menu.place(hand.position);
        let forward = hand.rotation.turn(point(0.0, 0.0, -1.0));
        let towards = seen_from_the_menu.rotation.turn(forward);
        if towards.z >= 0.0 || from.z <= 0.0 {
            return None;
        }
        let hit = from.plus(towards.times(from.z / -towards.z));
        let x = hit.x / look::METRES_PER_PIXEL + look::WIDTH as f32 / 2.0;
        let y = look::HEIGHT as f32 / 2.0 - hit.y / look::METRES_PER_PIXEL;
        let inside = x >= 0.0 && y >= 0.0 && x < look::WIDTH as f32 && y < look::HEIGHT as f32;
        inside.then_some(Pointer {
            x,
            y,
            from: hand.position,
            to: self.place.place(hit),
        })
    }

    pub fn take_new_picture(&mut self) -> Option<&Canvas> {
        if !self.picture_is_new {
            return None;
        }
        self.picture_is_new = false;
        Some(&self.canvas)
    }

    /// `eye_distance` is how far apart the eyes are, in metres.
    pub fn quads_for_each_eye(&self, head: Pose, eye_distance: f32) -> Vec<Vec<Quad>> {
        if self.shown <= 0.0 {
            return Vec::new();
        }
        let mut eyes = Vec::new();
        let sides = [
            (Eye::Left, -eye_distance / 2.0),
            (Eye::Right, eye_distance / 2.0),
        ];
        for (which, sideways) in sides {
            let eye = Pose {
                position: head.place(point(sideways, 0.0, 0.0)),
                rotation: head.rotation,
            };
            eyes.push(self.quads_for(eye, field_of_view(which)));
        }
        eyes
    }

    fn quads_for(&self, eye: Pose, sees: FieldOfView) -> Vec<Quad> {
        let lens = Matrix::eye_picture(sees, NEAREST_DRAWN);
        let picture_from_room = lens.after(Matrix::from_pose(eye.backwards()));
        let shown = gently(self.shown);
        let size = SIZE_AT_THE_START + (1.0 - SIZE_AT_THE_START) * shown;
        let (width, height) = size_in_the_room();
        let mut place = self.place;
        place.position.y -= RISES_WHILE_OPENING * (1.0 - shown);
        let room_from_menu =
            Matrix::from_pose(place).after(Matrix::stretch(width * size, height * size));
        let mut dot = NO_DOT;
        if let Some(pointer) = self.pointer {
            dot = [
                pointer.x / look::WIDTH as f32,
                pointer.y / look::HEIGHT as f32,
                look::DOT_RADIUS / look::WIDTH as f32,
                look::WIDTH as f32 / look::HEIGHT as f32,
            ];
        }
        let dimming = Quad {
            picture_from_quad: Matrix::stretch(2.0, 2.0),
            dot: [DIM * shown, DIM * shown, 0.0, 0.0],
            color: DIM_COLOR,
        };
        let menu = Quad {
            picture_from_quad: picture_from_room.after(room_from_menu),
            dot,
            color: [shown, 0.0, 0.0, 0.0],
        };
        let mut quads = vec![dimming, menu];
        for hand in &self.hands {
            let forward = hand.rotation.turn(point(0.0, 0.0, -1.0));
            let mut points_to = hand.position.plus(forward.times(RAY_LENGTH_PAST_THE_MENU));
            let mut shows = RAY_SHOWS_PAST_THE_MENU;
            if let Some(pointer) = self.pointer
                && pointer.from == hand.position
            {
                points_to = pointer.to;
                shows = RAY_SHOWS_AT_THE_HAND;
            }
            let ray = bar(hand.position, points_to, RAY_WIDTH, eye.position);
            quads.push(Quad {
                picture_from_quad: picture_from_room.after(ray),
                dot: [shows * shown, RAY_SHOWS_AT_THE_MENU * shown, 0.0, 0.0],
                color: RAY_COLOR,
            });
            let back = hand.position.plus(forward.times(HAND_STARTS));
            let front = hand.position.plus(forward.times(HAND_ENDS));
            let body = bar(back, front, HAND_WIDTH, eye.position);
            quads.push(Quad {
                picture_from_quad: picture_from_room.after(body),
                dot: [HAND_SHOWS * shown, HAND_SHOWS * shown, 0.0, 0.0],
                color: RAY_COLOR,
            });
        }
        quads
    }
}

impl Default for Overlay {
    fn default() -> Overlay {
        Overlay::new()
    }
}

fn cross(a: Position, b: Position) -> Position {
    point(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

/// A flat bar from one place to another that turns its face to the eye, like a ray of light.
fn bar(from: Position, to: Position, width: f32, eye: Position) -> Matrix {
    let along = to.minus(from);
    let middle = from.plus(along.times(0.5));
    let sideways = cross(along, eye.minus(middle));
    let length = sideways.dot(sideways).sqrt().max(f32::MIN_POSITIVE);
    let across = sideways.times(width / length);
    Matrix::from_columns(along, across, point(0.0, 0.0, 1.0), middle)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE_DISTANCE: f32 = 0.063;
    const SECOND: u64 = 1_000_000_000;
    /// The dimming comes first, then the menu.
    const MENU: usize = 1;

    const HEAD: Pose = Pose {
        position: Position {
            x: 0.0,
            y: 1.6,
            z: 0.0,
        },
        rotation: Rotation::NONE,
    };

    fn hands() -> Hands {
        Hands {
            head: Some(HEAD),
            left: None,
            right: None,
            left_input: ControllerState::RELEASED,
            right_input: ControllerState::RELEASED,
        }
    }

    fn with_menu_down() -> Hands {
        let mut hands = hands();
        hands.left_input.menu_button = true;
        hands
    }

    fn opened() -> Overlay {
        let mut overlay = Overlay::new();
        overlay.step(&with_menu_down(), Facts::default());
        overlay.step(&hands(), Facts::default());
        overlay.move_on(0);
        overlay.move_on(SECOND);
        overlay
    }

    fn hand_pointing_at(overlay: &Overlay, x: f32, y: f32) -> Pose {
        let across = (x - look::WIDTH as f32 / 2.0) * look::METRES_PER_PIXEL;
        let up = (look::HEIGHT as f32 / 2.0 - y) * look::METRES_PER_PIXEL;
        Pose {
            position: overlay.place.place(point(across, up, 0.5)),
            rotation: overlay.place.rotation,
        }
    }

    fn pointing_at(overlay: &Overlay, press: Press, trigger: f32) -> Hands {
        let buttons = page::buttons(overlay.page, &overlay.facts);
        let button = buttons.iter().find(|button| button.press == press).unwrap();
        let area = button.area;
        let mut hands = hands();
        hands.right = Some(hand_pointing_at(overlay, area.middle_x(), area.middle_y()));
        hands.right_input.trigger = trigger;
        hands
    }

    fn press(overlay: &mut Overlay, press: Press) -> Vec<Press> {
        let facts = overlay.facts.clone();
        let aimed = pointing_at(overlay, press.clone(), 0.0);
        overlay.step(&aimed, facts.clone());
        let pulled = pointing_at(overlay, press, 1.0);
        overlay.step(&pulled, facts)
    }

    #[test]
    fn the_menu_button_opens_it_and_the_next_press_closes_it() {
        let mut overlay = Overlay::new();
        assert!(!overlay.is_open());

        overlay.step(&with_menu_down(), Facts::default());
        assert!(overlay.is_open());
        overlay.step(&with_menu_down(), Facts::default());
        assert!(overlay.is_open());
        overlay.step(&hands(), Facts::default());
        overlay.step(&with_menu_down(), Facts::default());

        assert!(!overlay.is_open());
    }

    #[test]
    fn it_does_not_open_while_the_head_is_not_tracked() {
        let mut overlay = Overlay::new();
        let mut hands = with_menu_down();
        hands.head = None;

        overlay.step(&hands, Facts::default());

        assert!(!overlay.is_open());
    }

    #[test]
    fn it_opens_in_front_of_you_a_bit_below_your_eyes() {
        let mut overlay = Overlay::new();
        let mut hands = with_menu_down();
        hands.head = Some(Pose {
            position: HEAD.position,
            rotation: Rotation::to_the_left(std::f32::consts::FRAC_PI_2),
        });

        overlay.step(&hands, Facts::default());

        let place = overlay.place.position;
        assert!((place.x + 1.5).abs() < 1e-5);
        assert!((place.y - 1.5).abs() < 1e-5);
        assert!(place.z.abs() < 1e-5);
    }

    #[test]
    fn opening_makes_a_new_picture_once() {
        let mut overlay = opened();

        assert!(overlay.take_new_picture().is_some());
        assert!(overlay.take_new_picture().is_none());
    }

    #[test]
    fn a_hand_aimed_at_a_button_points_at_it() {
        let mut overlay = opened();
        overlay.take_new_picture();

        let aimed = pointing_at(&overlay, Press::Recenter, 0.0);
        let presses = overlay.step(&aimed, Facts::default());

        assert!(presses.is_empty());
        assert!(overlay.pointed.is_some());
        assert!(overlay.take_new_picture().is_some());
    }

    #[test]
    fn a_hand_aimed_away_points_at_nothing() {
        let mut overlay = opened();
        let mut hands = hands();
        hands.right = Some(Pose {
            position: HEAD.position,
            rotation: Rotation::to_the_left(std::f32::consts::PI),
        });

        overlay.step(&hands, Facts::default());

        assert_eq!(overlay.pointer, None);
    }

    #[test]
    fn pulling_the_trigger_on_a_button_presses_it_once() {
        let mut overlay = opened();

        let first = press(&mut overlay, Press::Recenter);
        let held = pointing_at(&overlay, Press::Recenter, 1.0);
        let second = overlay.step(&held, Facts::default());

        assert_eq!(first, vec![Press::Recenter]);
        assert!(second.is_empty());
        assert!(overlay.is_open());
    }

    #[test]
    fn the_pointing_hand_feels_a_button_once_and_feels_a_press_more() {
        let mut overlay = opened();
        let aimed = pointing_at(&overlay, Press::Recenter, 0.0);

        overlay.step(&aimed, Facts::default());
        let touch = overlay.take_tick();
        overlay.step(&aimed, Facts::default());
        let still_there = overlay.take_tick();
        press(&mut overlay, Press::Recenter);
        let pressed = overlay.take_tick();

        assert_eq!(touch.map(|tick| tick.feel), Some(Feel::Touch));
        assert_eq!(still_there, None);
        assert_eq!(pressed.map(|tick| tick.feel), Some(Feel::Press));
    }

    #[test]
    fn back_to_the_game_closes_it_and_is_not_passed_on() {
        let mut overlay = opened();

        let presses = press(&mut overlay, Press::BackToTheGame);

        assert!(presses.is_empty());
        assert!(!overlay.is_open());
    }

    #[test]
    fn quitting_the_game_closes_it_and_is_passed_on() {
        let mut overlay = Overlay::new();
        let facts = Facts {
            a_game_is_running: true,
            ..Facts::default()
        };
        overlay.step(&with_menu_down(), facts.clone());
        overlay.step(&hands(), facts);

        let presses = press(&mut overlay, Press::QuitTheGame);

        assert_eq!(presses, vec![Press::QuitTheGame]);
        assert!(!overlay.is_open());
    }

    #[test]
    fn the_plugins_page_opens_and_goes_back() {
        let mut overlay = opened();

        press(&mut overlay, Press::ShowPlugins);
        assert_eq!(overlay.page, Page::Plugins);
        let mut released = hands();
        released.right_input.trigger = 0.0;
        overlay.step(&released, Facts::default());
        press(&mut overlay, Press::ShowHome);

        assert_eq!(overlay.page, Page::Home);
    }

    #[test]
    fn new_facts_make_a_new_picture() {
        let mut overlay = opened();
        overlay.take_new_picture();
        overlay.step(&hands(), Facts::default());
        assert!(overlay.take_new_picture().is_none());

        let facts = Facts {
            time: String::from("12:34"),
            ..Facts::default()
        };
        overlay.step(&hands(), facts);

        assert!(overlay.take_new_picture().is_some());
    }

    #[test]
    fn the_game_dims_and_the_menu_grows_while_it_opens() {
        let mut overlay = Overlay::new();
        overlay.step(&with_menu_down(), Facts::default());
        overlay.move_on(0);
        assert!(overlay.quads_for_each_eye(HEAD, EYE_DISTANCE).is_empty());

        overlay.move_on(SECOND / 10);
        let halfway = overlay.quads_for_each_eye(HEAD, EYE_DISTANCE);
        overlay.move_on(SECOND);
        let open = overlay.quads_for_each_eye(HEAD, EYE_DISTANCE);

        assert_eq!(halfway[0][0].color, DIM_COLOR);
        assert_eq!(halfway[0][0].dot[0], DIM * 0.5);
        assert_eq!(halfway[0][MENU].color[0], 0.5);
        assert_eq!(open[0][0].dot[0], DIM);
        assert_eq!(open[0][MENU].color[0], 1.0);
        let width_of = |quad: &Quad| {
            let left = quad.picture_from_quad.place([-0.5, 0.0, 0.0, 1.0]);
            let right = quad.picture_from_quad.place([0.5, 0.0, 0.0, 1.0]);
            right[0] / right[3] - left[0] / left[3]
        };
        assert!(width_of(&halfway[0][MENU]) < width_of(&open[0][MENU]));
    }

    #[test]
    fn a_closing_menu_fades_out_and_is_then_gone() {
        let mut overlay = opened();
        overlay.close();

        overlay.move_on(SECOND + SECOND / 10);
        let fading = overlay.quads_for_each_eye(HEAD, EYE_DISTANCE);
        overlay.move_on(2 * SECOND);

        assert!(!overlay.is_open());
        assert_eq!(fading[0][MENU].color[0], 0.5);
        assert!(overlay.quads_for_each_eye(HEAD, EYE_DISTANCE).is_empty());
    }

    #[test]
    fn a_closed_menu_draws_nothing() {
        assert!(
            Overlay::new()
                .quads_for_each_eye(HEAD, EYE_DISTANCE)
                .is_empty()
        );
    }

    #[test]
    fn the_middle_of_the_menu_lands_towards_the_nose_in_each_eye() {
        let overlay = opened();

        let eyes = overlay.quads_for_each_eye(HEAD, EYE_DISTANCE);

        assert_eq!(eyes.len(), 2);
        let left = eyes[0][MENU].picture_from_quad.place([0.0, 0.0, 0.0, 1.0]);
        let right = eyes[1][MENU].picture_from_quad.place([0.0, 0.0, 0.0, 1.0]);
        assert!(left[3] > 1.0);
        assert!(left[0] / left[3] > 0.2 && left[0] / left[3] < 0.4);
        assert!(right[0] / right[3] < -0.2 && right[0] / right[3] > -0.4);
        assert!((left[1] / left[3] - right[1] / right[3]).abs() < 0.001);
    }

    #[test]
    fn a_pointing_hand_adds_a_dot_and_a_ray() {
        let mut overlay = opened();
        let aimed = pointing_at(&overlay, Press::Recenter, 0.0);
        overlay.step(&aimed, Facts::default());

        let eyes = overlay.quads_for_each_eye(HEAD, EYE_DISTANCE);

        assert_eq!(eyes[0].len(), 4);
        assert!(eyes[0][MENU].dot[2] > 0.0);
        assert_eq!(eyes[0][2].color, RAY_COLOR);
        assert_eq!(eyes[0][2].dot[0], RAY_SHOWS_AT_THE_HAND);
    }

    #[test]
    fn a_hand_aimed_away_is_still_drawn_with_a_fainter_ray() {
        let mut overlay = opened();
        let mut behind = HEAD;
        behind.rotation = Rotation::to_the_left(std::f32::consts::PI);
        let mut away = hands();
        away.left = Some(behind);
        overlay.step(&away, Facts::default());

        let eyes = overlay.quads_for_each_eye(HEAD, EYE_DISTANCE);

        assert!(overlay.pointer.is_none());
        assert_eq!(eyes[0].len(), 4);
        assert_eq!(eyes[0][2].dot[0], RAY_SHOWS_PAST_THE_MENU);
        assert_eq!(eyes[0][3].dot[0], HAND_SHOWS);
    }
}
