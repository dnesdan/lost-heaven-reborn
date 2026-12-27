//! Native profile unlocks shared by the menu, gameplay and slot writers.
//! The campaign garage and its theft permissions are separate slot data.
//! mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:307-334,361-381.
#![forbid(unsafe_code)]

use super::{
    atomic_write_file, binary_profile_path, decode_gstream, encode_gstream, path_absent,
    read_save_file,
};
use crate::game_loadsave_lifecycle::FreerideProfile;
use crate::load_save_ui::{
    ProfileFileHead, PROFILE_HEAD_BYTES, PROFILE_MAGIC, PROFILE_NAME_LENGTH, PROFILE_VERSION,
    STREAM_HEAD_BYTES,
};
use std::path::{Path, PathBuf};

struct ProfileFile {
    head: ProfileFileHead,
    // Settings, controls and any other records remain opaque to this writer.
    payload: Vec<u8>,
    stream_header: Option<[u8; STREAM_HEAD_BYTES]>,
}

fn stored_name(name: &str) -> &str {
    let name = match name.trim() {
        "" => "Tommy",
        value => value,
    };
    &name[..name.floor_char_boundary(PROFILE_NAME_LENGTH.min(name.len()))]
}

impl ProfileFile {
    fn new(path: &Path, number: u32, name: &str) -> Result<Self, String> {
        // Reusing a number after a lost .sav must not give a new profile
        // an orphaned slot, even if the player chooses the very same name.
        let slot = path.with_extension("000");
        if !path_absent(&slot)? || !path_absent(&slot.with_added_extension("lhrsave"))? {
            return Err(format!(
                "save slot without its profile '{}'",
                path.display()
            ));
        }
        let mut head = ProfileFileHead {
            magic: PROFILE_MAGIC,
            version: PROFILE_VERSION,
            number,
            ..Default::default()
        };
        let name = stored_name(name);
        head.name[..name.len()].copy_from_slice(name.as_bytes());
        Ok(Self {
            head,
            payload: vec![0; PROFILE_HEAD_BYTES],
            stream_header: None,
        })
    }

    fn read(path: &Path, number: u32) -> Result<Option<Self>, String> {
        let Some(bytes) = read_save_file(path)? else {
            return Ok(None);
        };
        let payload = decode_gstream(PROFILE_MAGIC, &bytes)
            .map_err(|error| format!("invalid profile '{}': {error}", path.display()))?;
        let head = ProfileFileHead::from_bytes(&payload)
            .ok_or_else(|| format!("truncated profile header '{}'", path.display()))?;
        if head.magic != PROFILE_MAGIC || head.version != PROFILE_VERSION || head.number != number {
            return Err(format!("invalid profile header for '{}'", path.display()));
        }
        let mut header = [0; STREAM_HEAD_BYTES];
        header.copy_from_slice(&bytes[..STREAM_HEAD_BYTES]);
        Ok(Some(Self {
            head,
            payload,
            stream_header: Some(header),
        }))
    }

    fn write(mut self, path: &Path, unlocks: FreerideProfile) -> Result<(), String> {
        self.head.freeride_enabled = unlocks.freeride_enabled;
        self.head.freeride_cars = unlocks.freeride_cars;
        self.head.race_cars = unlocks.race_cars;
        self.payload[..PROFILE_HEAD_BYTES].copy_from_slice(&self.head.to_bytes());
        let mut bytes = encode_gstream(PROFILE_MAGIC, &self.payload);
        if let Some(header) = self.stream_header {
            bytes[..STREAM_HEAD_BYTES].copy_from_slice(&header);
        }
        atomic_write_file(path, &bytes)
    }

    fn unlocks(&self) -> FreerideProfile {
        FreerideProfile {
            race_cars: self.head.race_cars,
            freeride_enabled: self.head.freeride_enabled,
            freeride_cars: self.head.freeride_cars,
        }
    }
}

pub fn read_profile_head(dir: &Path, number: u32) -> Result<Option<ProfileFileHead>, String> {
    Ok(ProfileFile::read(&binary_profile_path(dir, number)?, number)?.map(|file| file.head))
}

/// The menu's persisted choice can be stale. Compare it with the native
/// owner, including older writers which cut through a UTF-8 character.
pub(super) fn selected_profile(
    dir: &Path,
    number: u32,
    name: &str,
) -> Result<Option<ProfileFileHead>, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err("invalid active profile name".into());
    }
    let owner = read_profile_head(dir, number)?;
    if let Some(head) = &owner {
        let saved = head.name_str();
        let old_bytes = &name.as_bytes()[..name.len().min(PROFILE_NAME_LENGTH)];
        if !saved.trim().eq_ignore_ascii_case(name)
            && !saved.eq_ignore_ascii_case(stored_name(name))
            && !(head.name[..old_bytes.len()].eq_ignore_ascii_case(old_bytes)
                && head.name[old_bytes.len()] == 0)
        {
            return Err(format!(
                "active profile no longer matches mafia{number:03}.sav"
            ));
        }
    }
    Ok(owner)
}

/// Selecting a profile or writing a companion slot must leave an existing
/// profile intact, including a user's pre-existing unlocked cars.
pub fn ensure_profile(dir: &Path, number: u32, name: &str) -> Result<PathBuf, String> {
    let path = binary_profile_path(dir, number)?;
    if ProfileFile::read(&path, number)?.is_none() {
        ProfileFile::new(&path, number, name)?.write(&path, FreerideProfile::NEW_PROFILE)?;
    }
    Ok(path)
}

/// A session remembers which profile it started under. All in-game mutations
/// remain in MissionLoadSession. Only compare with this baseline at shutdown.
pub struct ProfileProgress {
    path: PathBuf,
    number: u32,
    name: String,
    initial: Option<FreerideProfile>,
}

impl ProfileProgress {
    pub fn open(dir: &Path, number: u32, name: &str) -> Result<Self, String> {
        let path = binary_profile_path(dir, number)?;
        let initial = ProfileFile::read(&path, number)?.map(|file| file.unlocks());
        Ok(Self {
            path,
            number,
            name: name.into(),
            initial,
        })
    }

    pub fn unlocks(&self) -> FreerideProfile {
        self.initial.unwrap_or(FreerideProfile::NEW_PROFILE)
    }

    /// The caller samples the final profile after GarageGameDone, including
    /// on a failed mission. Re-read unrelated settings before writing.
    pub fn finish(self, final_unlocks: FreerideProfile) -> Result<(), String> {
        if final_unlocks == self.unlocks() {
            return Ok(());
        }
        let file = match ProfileFile::read(&self.path, self.number)? {
            Some(file) if file.unlocks() == final_unlocks => return Ok(()),
            Some(file) if file.unlocks() == self.unlocks() => file,
            None if self.initial.is_none() => {
                ProfileFile::new(&self.path, self.number, &self.name)?
            }
            _ => {
                return Err(format!(
                    "profile '{}' changed during gameplay",
                    self.path.display()
                ))
            }
        };
        file.write(&self.path, final_unlocks)
    }
}
