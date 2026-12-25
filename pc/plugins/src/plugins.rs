use crate::lines::{Device, Update};
use crate::plugin::{Page, Plugin, PluginState};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use yume_common::Pose;

const ANYONE_MAY_RUN_IT: u32 = 0o111;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Changes {
    pub space: Pose,
    pub devices: [Pose; Device::ALL.len()],
}

impl Changes {
    pub const NONE: Changes = Changes {
        space: Pose::IDENTITY,
        devices: [Pose::IDENTITY; Device::ALL.len()],
    };

    pub fn of(&self, device: Device) -> Pose {
        self.devices[device.index()]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginStatus {
    pub name: String,
    pub state: PluginState,
}

pub struct Plugins {
    plugins: Vec<Plugin>,
    off_file: Option<PathBuf>,
}

fn programs_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut programs = Vec::new();
    for entry in entries.flatten() {
        let Ok(about) = entry.metadata() else {
            continue;
        };
        if about.is_file() && about.permissions().mode() & ANYONE_MAY_RUN_IT != 0 {
            programs.push(entry.path());
        }
    }
    programs.sort();
    programs
}

fn names_in(off_file: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(off_file) else {
        return Vec::new();
    };
    text.lines().map(String::from).collect()
}

impl Plugins {
    pub fn none() -> Plugins {
        Plugins {
            plugins: Vec::new(),
            off_file: None,
        }
    }

    pub fn in_folder(folder: &Path, off_file: &Path) -> Plugins {
        let switched_off = names_in(off_file);
        let mut plugins = Vec::new();
        for program in programs_in(folder) {
            let mut plugin = Plugin::new(&program);
            if !switched_off.contains(&plugin.name) {
                plugin.switch_on();
            }
            plugins.push(plugin);
        }
        Plugins {
            plugins,
            off_file: Some(off_file.to_path_buf()),
        }
    }

    pub fn switch(&mut self, name: &str, on: bool, now_nanos: u64) {
        for plugin in &mut self.plugins {
            if plugin.name == name {
                match on {
                    true => plugin.switch_on(),
                    false => plugin.switch_off(),
                }
            }
        }
        self.save_which_are_off(now_nanos);
    }

    fn save_which_are_off(&self, now_nanos: u64) {
        let Some(off_file) = &self.off_file else {
            return;
        };
        let mut text = String::new();
        for plugin in &self.plugins {
            if plugin.state(now_nanos) == PluginState::Off {
                text += &format!("{}\n", plugin.name);
            }
        }
        if let Err(error) = fs::write(off_file, text) {
            println!("could not save which plugins are off: {error}");
        }
    }

    pub fn tell(&mut self, update: &Update, now_nanos: u64) {
        for plugin in &mut self.plugins {
            plugin.tell(update, now_nanos);
        }
    }

    pub fn listen(&mut self) {
        for plugin in &mut self.plugins {
            plugin.listen();
        }
    }

    pub fn changes(&self, now_nanos: u64) -> Changes {
        let mut changes = Changes::NONE;
        for plugin in &self.plugins {
            if plugin.state(now_nanos) != PluginState::Running {
                continue;
            }
            changes.space = changes.space.moved_by(plugin.space());
            for device in Device::ALL {
                let so_far = changes.devices[device.index()];
                changes.devices[device.index()] = so_far.moved_by(plugin.device(device));
            }
        }
        changes
    }

    pub fn statuses(&self, now_nanos: u64) -> Vec<PluginStatus> {
        let mut statuses = Vec::new();
        for plugin in &self.plugins {
            statuses.push(PluginStatus {
                name: plugin.name.clone(),
                state: plugin.state(now_nanos),
            });
        }
        statuses
    }

    pub fn pages(&self, now_nanos: u64) -> Vec<(String, Page)> {
        let mut pages = Vec::new();
        for plugin in &self.plugins {
            if plugin.state(now_nanos) == PluginState::Running {
                pages.push((plugin.name.clone(), plugin.page().clone()));
            }
        }
        pages
    }

    pub fn press(&mut self, shown_place: usize, button: usize, now_nanos: u64) {
        let mut running = self
            .plugins
            .iter_mut()
            .filter(|plugin| plugin.state(now_nanos) == PluginState::Running);
        if let Some(plugin) = running.nth(shown_place) {
            plugin.press(button);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};
    use std::thread::sleep;
    use std::time::Duration;
    use yume_common::{ControllerState, TrackerPoses};

    const SECOND: u64 = 1_000_000_000;
    const ANSWERS: &str = "#!/bin/sh
while read word rest; do
  if [ \"$word\" = pressed ]; then echo \"device waist 0 1 0 0 0 0 1\"; fi
  if [ \"$word\" = frame ]; then
    echo \"space 1 0 0 0 0 0 1\"; echo page; echo \"line hello\"; echo \"button Go\"; echo done
  fi
done
";
    const LEAVES: &str = "#!/bin/sh\nread word\necho \"space 1 0 0 0 0 0 1\"\necho done\n";
    const HANGS: &str = "#!/bin/sh\nread word\necho \"space 1 0 0 0 0 0 1\"\nexec sleep 100\n";

    static ONE_TEST_AT_A_TIME: Mutex<()> = Mutex::new(());

    struct Folder {
        path: PathBuf,
        _turn: MutexGuard<'static, ()>,
    }

    impl Folder {
        fn new(test: &str) -> Folder {
            let turn = ONE_TEST_AT_A_TIME.lock();
            let name = format!("yume-plugins-{}-{test}", std::process::id());
            let path = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(path.join("plugins")).unwrap();
            Folder {
                path,
                _turn: turn.unwrap_or_else(|poisoned| poisoned.into_inner()),
            }
        }

        fn add(&self, name: &str, script: &str) {
            let program = self.path.join("plugins").join(name);
            fs::write(&program, script).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn off_file(&self) -> PathBuf {
            self.path.join("plugins_off")
        }

        fn plugins(&self) -> Plugins {
            Plugins::in_folder(&self.path.join("plugins"), &self.off_file())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn update() -> Update {
        Update {
            head: None,
            left: None,
            right: None,
            trackers: TrackerPoses::NONE,
            left_input: ControllerState::RELEASED,
            right_input: ControllerState::RELEASED,
        }
    }

    fn listen_until(plugins: &mut Plugins, is_reached: impl Fn(&Plugins) -> bool) {
        for _ in 0..400 {
            plugins.listen();
            if is_reached(plugins) {
                return;
            }
            sleep(Duration::from_millis(5));
        }
        panic!("the plugin did not get there in two seconds");
    }

    fn state_of(plugins: &Plugins, now_nanos: u64) -> PluginState {
        plugins.statuses(now_nanos)[0].state
    }

    #[test]
    fn without_a_folder_there_are_no_plugins_and_no_changes() {
        let folder = Folder::new("none");
        let mut plugins = Plugins::in_folder(&folder.path.join("missing"), &folder.off_file());

        plugins.tell(&update(), 0);
        plugins.listen();

        assert!(plugins.statuses(0).is_empty());
        assert_eq!(plugins.changes(0), Changes::NONE);
    }

    #[test]
    fn only_files_that_may_be_run_are_plugins() {
        let folder = Folder::new("notes");
        fs::write(folder.path.join("plugins").join("notes.txt"), "hello").unwrap();
        folder.add("mover", ANSWERS);

        let plugins = folder.plugins();

        assert_eq!(plugins.statuses(0).len(), 1);
        assert_eq!(plugins.statuses(0)[0].name, "mover");
    }

    #[test]
    fn a_plugin_moves_the_space_and_shows_its_page() {
        let folder = Folder::new("answers");
        folder.add("mover", ANSWERS);
        let mut plugins = folder.plugins();

        plugins.tell(&update(), 0);
        listen_until(&mut plugins, |plugins| {
            plugins.changes(0).space.position.x == 1.0
        });

        assert_eq!(state_of(&plugins, 0), PluginState::Running);
        let pages = plugins.pages(0);
        assert_eq!(pages[0].0, "mover");
        assert_eq!(pages[0].1.lines, vec![String::from("hello")]);
        assert_eq!(pages[0].1.buttons, vec![String::from("Go")]);
    }

    #[test]
    fn two_plugins_add_up() {
        let folder = Folder::new("two");
        folder.add("a", ANSWERS);
        folder.add("b", ANSWERS);
        let mut plugins = folder.plugins();

        plugins.tell(&update(), 0);

        listen_until(&mut plugins, |plugins| {
            plugins.changes(0).space.position.x == 2.0
        });
    }

    #[test]
    fn a_pressed_button_is_told_to_the_plugin() {
        let folder = Folder::new("press");
        folder.add("mover", ANSWERS);
        let mut plugins = folder.plugins();
        plugins.tell(&update(), 0);
        listen_until(&mut plugins, |plugins| {
            !plugins.pages(0)[0].1.buttons.is_empty()
        });

        plugins.press(0, 0, 0);
        plugins.tell(&update(), 0);

        listen_until(&mut plugins, |plugins| {
            plugins.changes(0).of(Device::Waist).position.y == 1.0
        });
    }

    #[test]
    fn a_plugin_that_leaves_is_stopped_and_its_changes_are_dropped() {
        let folder = Folder::new("leaves");
        folder.add("mover", LEAVES);
        let mut plugins = folder.plugins();

        plugins.tell(&update(), 0);
        listen_until(&mut plugins, |plugins| {
            state_of(plugins, 0) == PluginState::Stopped
        });

        assert_eq!(plugins.changes(0), Changes::NONE);
        assert!(plugins.pages(0).is_empty());
    }

    #[test]
    fn a_plugin_that_hangs_is_not_answering_and_its_changes_are_dropped() {
        let folder = Folder::new("hangs");
        folder.add("mover", HANGS);
        let mut plugins = folder.plugins();

        plugins.tell(&update(), 0);
        listen_until(&mut plugins, |plugins| {
            plugins.changes(0).space.position.x == 1.0
        });

        assert_eq!(state_of(&plugins, SECOND / 2), PluginState::Running);
        assert_eq!(state_of(&plugins, 2 * SECOND), PluginState::NotAnswering);
        assert_eq!(plugins.changes(2 * SECOND), Changes::NONE);
    }

    #[test]
    fn a_plugin_that_was_switched_off_stays_off_the_next_time() {
        let folder = Folder::new("off");
        folder.add("mover", ANSWERS);
        let mut plugins = folder.plugins();

        plugins.switch("mover", false, 0);
        assert_eq!(state_of(&plugins, 0), PluginState::Off);
        let mut next_time = folder.plugins();
        assert_eq!(state_of(&next_time, 0), PluginState::Off);
        next_time.switch("mover", true, 0);

        assert_eq!(state_of(&folder.plugins(), 0), PluginState::Running);
    }

    #[test]
    fn a_file_that_cannot_be_run_is_stopped() {
        let folder = Folder::new("broken");
        folder.add("broken", "this is not a program");

        let plugins = folder.plugins();

        assert_eq!(state_of(&plugins, 0), PluginState::Stopped);
    }
}
