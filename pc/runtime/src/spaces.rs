use crate::pose_math::{combine, inverse};
use openxr_sys as xr;
use yume_ipc::Side;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Origin {
    Local,
    Head,
    Hand(Side),
    Action { action: u64, side: Option<Side> },
}

#[derive(Debug, Clone, Copy)]
pub struct Space {
    pub handle: u64,
    pub origin: Origin,
    pub offset: xr::Posef,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Poses {
    pub head: Option<xr::Posef>,
    pub left_hand: Option<xr::Posef>,
    pub right_hand: Option<xr::Posef>,
}

impl Space {
    fn pose_in_local(&self, poses: &Poses) -> Option<xr::Posef> {
        match self.origin {
            Origin::Local => Some(self.offset),
            Origin::Head => Some(combine(poses.head?, self.offset)),
            Origin::Hand(Side::Left) => Some(combine(poses.left_hand?, self.offset)),
            Origin::Hand(Side::Right) => Some(combine(poses.right_hand?, self.offset)),
            Origin::Action { .. } => None,
        }
    }
}

pub fn locate(space: &Space, base: &Space, poses: &Poses) -> Option<xr::Posef> {
    let space_pose = space.pose_in_local(poses)?;
    let base_pose = base.pose_in_local(poses)?;
    Some(combine(inverse(base_pose), space_pose))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose_math::test_poses::*;

    fn space(origin: Origin, offset: xr::Posef) -> Space {
        Space {
            handle: 1,
            origin,
            offset,
        }
    }

    fn only(head: Option<xr::Posef>) -> Poses {
        Poses {
            head,
            left_hand: None,
            right_hand: None,
        }
    }

    fn local() -> Space {
        space(Origin::Local, xr::Posef::IDENTITY)
    }

    fn head_space() -> Space {
        space(Origin::Head, xr::Posef::IDENTITY)
    }

    #[test]
    fn the_head_space_seen_from_local_is_the_head_pose() {
        let head = facing_left_at(0.5, 1.6, -0.25);

        let located = locate(&head_space(), &local(), &only(Some(head))).unwrap();

        assert_close(located, head);
    }

    #[test]
    fn local_seen_from_the_head_is_the_head_pose_backwards() {
        let head = facing_left_at(0.5, 1.6, -0.25);

        let located = locate(&local(), &head_space(), &only(Some(head))).unwrap();

        assert_close(located, inverse(head));
    }

    #[test]
    fn a_local_space_with_an_offset_sits_at_its_offset() {
        let two_metres_ahead = space(Origin::Local, at(0.0, 0.0, -2.0));

        let located = locate(&two_metres_ahead, &local(), &only(None)).unwrap();

        assert_close(located, at(0.0, 0.0, -2.0));
    }

    #[test]
    fn an_offset_on_the_head_follows_where_the_head_faces() {
        let head = facing_left_at(0.0, 1.6, 0.0);
        let in_front_of_the_face = space(Origin::Head, at(0.0, 0.0, -1.0));

        let located = locate(&in_front_of_the_face, &local(), &only(Some(head))).unwrap();

        assert_close(located, facing_left_at(-1.0, 1.6, 0.0));
    }

    #[test]
    fn two_local_spaces_do_not_need_the_head() {
        let base = space(Origin::Local, at(1.0, 0.0, 0.0));
        let other = space(Origin::Local, at(3.0, 0.0, 0.0));

        let located = locate(&other, &base, &only(None)).unwrap();

        assert_close(located, at(2.0, 0.0, 0.0));
    }

    #[test]
    fn the_head_cannot_be_located_while_it_is_not_tracked() {
        assert!(locate(&head_space(), &local(), &only(None)).is_none());
        assert!(locate(&local(), &head_space(), &only(None)).is_none());
    }

    #[test]
    fn a_hand_space_follows_its_own_hand() {
        let poses = Poses {
            head: Some(at(0.0, 1.6, 0.0)),
            left_hand: Some(at(-0.2, 1.3, -0.4)),
            right_hand: None,
        };
        let left = space(Origin::Hand(Side::Left), xr::Posef::IDENTITY);
        let right = space(Origin::Hand(Side::Right), xr::Posef::IDENTITY);

        assert_close(
            locate(&left, &local(), &poses).unwrap(),
            at(-0.2, 1.3, -0.4),
        );
        assert!(locate(&right, &local(), &poses).is_none());
    }

    #[test]
    fn an_action_space_that_is_not_bound_to_a_hand_cannot_be_located() {
        let unbound = Origin::Action {
            action: 5,
            side: None,
        };
        let hand = space(unbound, xr::Posef::IDENTITY);
        let poses = only(Some(at(0.0, 1.6, 0.0)));

        assert!(locate(&hand, &local(), &poses).is_none());
        assert!(locate(&local(), &hand, &poses).is_none());
    }
}
