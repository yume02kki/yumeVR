use crate::{KEY_SIZE, PairKey};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use yume_protocol::HMD_ID_SIZE;

const ONLY_THE_OWNER_READS_AND_WRITES: u32 = 0o600;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StoredKey {
    pub hmd_id: [u8; HMD_ID_SIZE],
    pub key: PairKey,
}

pub fn config_file(name: &str) -> PathBuf {
    let folder = match (std::env::var("XDG_CONFIG_HOME"), std::env::var("HOME")) {
        (Ok(config), _) if !config.is_empty() => PathBuf::from(config),
        (_, Ok(home)) => PathBuf::from(home).join(".config"),
        _ => PathBuf::from("."),
    };
    folder.join("yumevr").join(name)
}

pub fn read_keys(path: &Path) -> Vec<StoredKey> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines().filter_map(read_line).collect()
}

pub fn write_keys(path: &Path, keys: &[StoredKey]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(ONLY_THE_OWNER_READS_AND_WRITES)
        .open(path)?;
    for stored in keys {
        writeln!(file, "{} {}", as_hex(&stored.hmd_id), as_hex(&stored.key.0))?;
    }
    Ok(())
}

fn read_line(line: &str) -> Option<StoredKey> {
    let (id, key) = line.trim().split_once(' ')?;
    Some(StoredKey {
        hmd_id: from_hex::<HMD_ID_SIZE>(id)?,
        key: PairKey(from_hex::<KEY_SIZE>(key)?),
    })
}

fn as_hex(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

fn from_hex<const LENGTH: usize>(text: &str) -> Option<[u8; LENGTH]> {
    if text.len() != LENGTH * 2 || !text.is_ascii() {
        return None;
    }
    let mut bytes = [0; LENGTH];
    for (position, byte) in bytes.iter_mut().enumerate() {
        let two_letters = &text[position * 2..position * 2 + 2];
        *byte = u8::from_str_radix(two_letters, 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn test_file(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("yume-pairing-{}", std::process::id()));
        folder.join(name)
    }

    fn two_keys() -> Vec<StoredKey> {
        vec![
            StoredKey {
                hmd_id: [0xAB; 16],
                key: PairKey([1; 32]),
            },
            StoredKey {
                hmd_id: [0x02; 16],
                key: PairKey([0xFE; 32]),
            },
        ]
    }

    #[test]
    fn keys_read_back_as_they_were_written() {
        let path = test_file("read_back");

        write_keys(&path, &two_keys()).unwrap();

        assert!(read_keys(&path) == two_keys());
    }

    #[test]
    fn only_the_owner_can_read_the_file() {
        let path = test_file("owner_only");

        write_keys(&path, &two_keys()).unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_missing_file_holds_no_keys() {
        assert!(read_keys(&test_file("never_written")).is_empty());
    }

    #[test]
    fn a_broken_line_is_skipped() {
        let path = test_file("broken");
        write_keys(&path, &two_keys()).unwrap();
        let mut text = fs::read_to_string(&path).unwrap();
        text.push_str("not a key\nabcd 1234\n");
        fs::write(&path, text).unwrap();

        assert!(read_keys(&path) == two_keys());
    }
}
