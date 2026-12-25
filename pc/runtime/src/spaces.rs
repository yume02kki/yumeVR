use crate::pose_math::{combine, inverse};
use openxr_sys as xr;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Origin {
    Local,
    Head,
    Action,
}

#[derive(Debug, Clone, Copy)]
pub struct Space {
    pub handle: u64,
    pub origin: Origin,
    pub offset: xr::Posef,
}

impl Space {
    fn pose_in_local(&self, head: Option<xr::Posef>) -> Option<xr::Posef> {
        match self.origin {
            Origin::Local => Some(self.offset),
            Origin::Head => Some(combine(head?, self.offset)),
            Origin::Action => None,
        }
    }
}

pub fn locate(space: &Space, base: &Space, head: Option<xr::Posef>) -> Option<xr::Posef> {
    let space_pose = space.pose_in_local(head)?;
    let base_pose = base.pose_in_local(head)?;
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

    fn local() -> Space {
        space(Origin::Local, xr::Posef::IDENTITY)
    }

    fn head_space() -> Space {
        space(Origin::Head, xr::Posef::IDENTITY)
    }

    #[test]
    fn the_head_space_seen_from_local_is_the_head_pose() {
        let head = facing_left_at(0.5, 1.6, -0.25);

        let located = locate(&head_space(), &local(), Some(head)).unwrap();

        assert_close(located, head);
    }

    #[test]
    fn local_seen_from_the_head_is_the_head_pose_backwards() {
        let head = facing_left_at(0.5, 1.6, -0.25);

        let located = locate(&local(), &head_space(), Some(head)).unwrap();

        assert_close(located, inverse(head));
    }

    #[test]
    fn a_local_space_with_an_offset_sits_at_its_offset() {
        let two_metres_ahead = space(Origin::Local, at(0.0, 0.0, -2.0));

        let located = locate(&two_metres_ahead, &local(), None).unwrap();

        assert_close(located, at(0.0, 0.0, -2.0));
    }

    #[test]
    fn an_offset_on_the_head_follows_where_the_head_faces() {
        let head = facing_left_at(0.0, 1.6, 0.0);
        let in_front_of_the_face = space(Origin::Head, at(0.0, 0.0, -1.0));

        let located = locate(&in_front_of_the_face, &local(), Some(head)).unwrap();

        assert_close(located, facing_left_at(-1.0, 1.6, 0.0));
    }

    #[test]
    fn two_local_spaces_do_not_need_the_head() {
        let base = space(Origin::Local, at(1.0, 0.0, 0.0));
        let other = space(Origin::Local, at(3.0, 0.0, 0.0));

        let located = locate(&other, &base, None).unwrap();

        assert_close(located, at(2.0, 0.0, 0.0));
    }

    #[test]
    fn the_head_cannot_be_located_while_it_is_not_tracked() {
        assert!(locate(&head_space(), &local(), None).is_none());
        assert!(locate(&local(), &head_space(), None).is_none());
    }

    #[test]
    fn an_action_space_cannot_be_located_yet() {
        let hand = space(Origin::Action, xr::Posef::IDENTITY);
        let head = Some(at(0.0, 1.6, 0.0));

        assert!(locate(&hand, &local(), head).is_none());
        assert!(locate(&local(), &hand, head).is_none());
    }
}
