use openxr_sys as xr;

#[derive(Default)]
pub struct Actions {
    sets: Vec<ActionSet>,
}

struct ActionSet {
    handle: u64,
    name: String,
    actions: Vec<Action>,
}

struct Action {
    handle: u64,
    name: String,
    kind: xr::ActionType,
}

impl Actions {
    pub fn add_set(&mut self, handle: u64, name: &str) -> Result<(), xr::Result> {
        if name.is_empty() {
            return Err(xr::Result::ERROR_NAME_INVALID);
        }
        if self.sets.iter().any(|set| set.name == name) {
            return Err(xr::Result::ERROR_NAME_DUPLICATED);
        }
        self.sets.push(ActionSet {
            handle,
            name: String::from(name),
            actions: Vec::new(),
        });
        Ok(())
    }

    pub fn remove_set(&mut self, set: u64) -> Result<(), xr::Result> {
        let Some(index) = self.sets.iter().position(|known| known.handle == set) else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        self.sets.remove(index);
        Ok(())
    }

    pub fn has_set(&self, set: u64) -> bool {
        self.sets.iter().any(|known| known.handle == set)
    }

    pub fn add_action(
        &mut self,
        set: u64,
        handle: u64,
        name: &str,
        kind: xr::ActionType,
    ) -> Result<(), xr::Result> {
        let Some(set) = self.sets.iter_mut().find(|known| known.handle == set) else {
            return Err(xr::Result::ERROR_HANDLE_INVALID);
        };
        if name.is_empty() {
            return Err(xr::Result::ERROR_NAME_INVALID);
        }
        if set.actions.iter().any(|action| action.name == name) {
            return Err(xr::Result::ERROR_NAME_DUPLICATED);
        }
        set.actions.push(Action {
            handle,
            name: String::from(name),
            kind,
        });
        Ok(())
    }

    pub fn remove_action(&mut self, action: u64) -> Result<(), xr::Result> {
        for set in &mut self.sets {
            let found = set.actions.iter().position(|known| known.handle == action);
            if let Some(index) = found {
                set.actions.remove(index);
                return Ok(());
            }
        }
        Err(xr::Result::ERROR_HANDLE_INVALID)
    }

    pub fn kind_of(&self, action: u64) -> Result<xr::ActionType, xr::Result> {
        for set in &self.sets {
            for known in &set.actions {
                if known.handle == action {
                    return Ok(known.kind);
                }
            }
        }
        Err(xr::Result::ERROR_HANDLE_INVALID)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: u64 = 10;
    const OTHER_SET: u64 = 11;
    const GRAB: u64 = 20;
    const QUIT: u64 = 21;
    const FLOAT: xr::ActionType = xr::ActionType::FLOAT_INPUT;
    const BOOLEAN: xr::ActionType = xr::ActionType::BOOLEAN_INPUT;

    fn one_set() -> Actions {
        let mut actions = Actions::default();
        actions.add_set(SET, "gameplay").unwrap();
        actions
    }

    #[test]
    fn a_set_exists_until_it_is_removed() {
        let mut actions = one_set();

        assert!(actions.has_set(SET));
        assert_eq!(actions.remove_set(SET), Ok(()));
        assert!(!actions.has_set(SET));
        assert_eq!(
            actions.remove_set(SET),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn two_sets_cannot_share_a_name() {
        let mut actions = one_set();

        assert_eq!(
            actions.add_set(OTHER_SET, "gameplay"),
            Err(xr::Result::ERROR_NAME_DUPLICATED)
        );
        assert_eq!(actions.add_set(OTHER_SET, "menu"), Ok(()));
    }

    #[test]
    fn a_set_needs_a_name() {
        let mut actions = Actions::default();

        assert_eq!(
            actions.add_set(SET, ""),
            Err(xr::Result::ERROR_NAME_INVALID)
        );
    }

    #[test]
    fn an_action_remembers_its_kind() {
        let mut actions = one_set();

        actions.add_action(SET, GRAB, "grab", FLOAT).unwrap();
        actions.add_action(SET, QUIT, "quit", BOOLEAN).unwrap();

        assert_eq!(actions.kind_of(GRAB), Ok(FLOAT));
        assert_eq!(actions.kind_of(QUIT), Ok(BOOLEAN));
    }

    #[test]
    fn an_action_needs_a_set_that_exists() {
        let mut actions = one_set();

        assert_eq!(
            actions.add_action(OTHER_SET, GRAB, "grab", FLOAT),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn two_actions_in_one_set_cannot_share_a_name() {
        let mut actions = one_set();
        actions.add_action(SET, GRAB, "grab", FLOAT).unwrap();

        assert_eq!(
            actions.add_action(SET, QUIT, "grab", BOOLEAN),
            Err(xr::Result::ERROR_NAME_DUPLICATED)
        );
        assert_eq!(
            actions.add_action(SET, QUIT, "", BOOLEAN),
            Err(xr::Result::ERROR_NAME_INVALID)
        );
    }

    #[test]
    fn two_sets_can_each_have_an_action_with_the_same_name() {
        let mut actions = one_set();
        actions.add_set(OTHER_SET, "menu").unwrap();
        actions.add_action(SET, GRAB, "select", FLOAT).unwrap();

        assert_eq!(
            actions.add_action(OTHER_SET, QUIT, "select", BOOLEAN),
            Ok(())
        );
    }

    #[test]
    fn a_removed_action_is_gone() {
        let mut actions = one_set();
        actions.add_action(SET, GRAB, "grab", FLOAT).unwrap();

        assert_eq!(actions.remove_action(GRAB), Ok(()));
        assert_eq!(actions.kind_of(GRAB), Err(xr::Result::ERROR_HANDLE_INVALID));
        assert_eq!(
            actions.remove_action(GRAB),
            Err(xr::Result::ERROR_HANDLE_INVALID)
        );
    }

    #[test]
    fn removing_a_set_removes_its_actions() {
        let mut actions = one_set();
        actions.add_action(SET, GRAB, "grab", FLOAT).unwrap();

        actions.remove_set(SET).unwrap();

        assert_eq!(actions.kind_of(GRAB), Err(xr::Result::ERROR_HANDLE_INVALID));
    }
}
