//! Native profile unlocks shared by the menu, gameplay and slot writers.
//! The campaign garage and its theft permissions are separate slot data.
//! mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:307-334,361-381.
#![forbid(unsafe_code)]

use super::retail_game_exe::{
    decode_retail_profile_bytes, encode_retail_profile_bytes, RetailProfileFile,
};
use super::{
    atomic_write_file, binary_profile_path_typed, decode_gstream, encode_gstream, path_absent,
    read_save_file, SaveGameError,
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
    fn new(path: &Path, number: u32, name: &str) -> Result<Self, SaveGameError> {
        // Reusing a number after a lost .sav must not give a new profile
        // an orphaned slot, even if the player chooses the very same name.
        let slot = path.with_extension("000");
        if !path_absent(&slot)? || !path_absent(&slot.with_added_extension("lhrsave"))? {
            return Err(SaveGameError::Validation(format!(
                "save slot without its profile '{}'",
                path.display()
            )));
        }
        let retail = RetailProfileFile::default_for(number, stored_name(name));
        Ok(Self {
            head: retail.head,
            payload: retail.to_payload_bytes(),
            stream_header: None,
        })
    }

    fn read(path: &Path, number: u32) -> Result<Option<Self>, SaveGameError> {
        let Some(bytes) = read_save_file(path)? else {
            return Ok(None);
        };
        let payload = decode_gstream(PROFILE_MAGIC, &bytes)
            .map_err(|error| error.with_prefix(&format!("invalid profile '{}'", path.display())))?;
        let head = ProfileFileHead::from_bytes(&payload).ok_or_else(|| {
            SaveGameError::Truncated(format!("truncated profile header '{}'", path.display()))
        })?;
        if head.magic != PROFILE_MAGIC {
            return Err(SaveGameError::InvalidMagic(format!(
                "invalid profile header for '{}'",
                path.display()
            )));
        }
        if head.version != PROFILE_VERSION {
            return Err(SaveGameError::UnsupportedVersion(format!(
                "invalid profile header for '{}'",
                path.display()
            )));
        }
        if head.number != number {
            return Err(SaveGameError::Validation(format!(
                "invalid profile header for '{}'",
                path.display()
            )));
        }
        let mut header = [0; STREAM_HEAD_BYTES];
        header.copy_from_slice(&bytes[..STREAM_HEAD_BYTES]);
        Ok(Some(Self {
            head,
            payload,
            stream_header: Some(header),
        }))
    }

    fn write(mut self, path: &Path, unlocks: FreerideProfile) -> Result<(), SaveGameError> {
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

/// Typed variant of [`read_profile_head`] returning structured [`SaveGameError`] diagnostics.
pub fn read_profile_head_typed(
    dir: &Path,
    number: u32,
) -> Result<Option<ProfileFileHead>, SaveGameError> {
    Ok(ProfileFile::read(&binary_profile_path_typed(dir, number)?, number)?.map(|file| file.head))
}

pub fn read_profile_head(dir: &Path, number: u32) -> Result<Option<ProfileFileHead>, String> {
    read_profile_head_typed(dir, number).map_err(String::from)
}

/// Typed variant of [`read_retail_profile`] decoding a full 1,052-byte retail PC
/// `Game.exe` `savegame/mafiaNNN.sav` profile (head + 60 controls + settings + `unknown_520`).
pub fn read_retail_profile_typed(
    dir: &Path,
    number: u32,
) -> Result<Option<RetailProfileFile>, SaveGameError> {
    let path = binary_profile_path_typed(dir, number)?;
    let Some(bytes) = read_save_file(&path)? else {
        return Ok(None);
    };
    let mut profile = decode_retail_profile_bytes(&bytes)
        .map_err(|error| error.with_prefix(&format!("invalid retail profile '{}'", path.display())))?;
    profile.head.number = number;
    Ok(Some(profile))
}

/// Read and decode a full retail PC `Game.exe` `savegame/mafiaNNN.sav` profile.
pub fn read_retail_profile(
    dir: &Path,
    number: u32,
) -> Result<Option<RetailProfileFile>, String> {
    read_retail_profile_typed(dir, number).map_err(String::from)
}

/// Typed variant of [`write_retail_profile`] atomically writing a full 1,052-byte retail PC
/// `Game.exe` `savegame/mafiaNNN.sav` profile.
pub fn write_retail_profile_typed(
    dir: &Path,
    profile: &RetailProfileFile,
) -> Result<PathBuf, SaveGameError> {
    let path = binary_profile_path_typed(dir, profile.head.number)?;
    let bytes = encode_retail_profile_bytes(profile);
    atomic_write_file(&path, &bytes)?;
    Ok(path)
}

/// Atomically write a full retail PC `Game.exe` `savegame/mafiaNNN.sav` profile.
pub fn write_retail_profile(dir: &Path, profile: &RetailProfileFile) -> Result<PathBuf, String> {
    write_retail_profile_typed(dir, profile).map_err(String::from)
}

/// The menu's persisted choice can be stale. Compare it with the native
/// owner, including older writers which cut through a UTF-8 character.
pub(super) fn selected_profile(
    dir: &Path,
    number: u32,
    name: &str,
) -> Result<Option<ProfileFileHead>, SaveGameError> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err(SaveGameError::Validation(
            "invalid active profile name".into(),
        ));
    }
    let owner = read_profile_head_typed(dir, number)?;
    if let Some(head) = &owner {
        let saved = head.name_str();
        let old_bytes = &name.as_bytes()[..name.len().min(PROFILE_NAME_LENGTH)];
        if !saved.trim().eq_ignore_ascii_case(name)
            && !saved.eq_ignore_ascii_case(stored_name(name))
            && !(head.name[..old_bytes.len()].eq_ignore_ascii_case(old_bytes)
                && head.name[old_bytes.len()] == 0)
        {
            return Err(SaveGameError::Validation(format!(
                "active profile no longer matches mafia{number:03}.sav"
            )));
        }
    }
    Ok(owner)
}

/// Typed variant of [`ensure_profile`] returning structured [`SaveGameError`] diagnostics.
pub fn ensure_profile_typed(dir: &Path, number: u32, name: &str) -> Result<PathBuf, SaveGameError> {
    let path = binary_profile_path_typed(dir, number)?;
    if ProfileFile::read(&path, number)?.is_none() {
        ProfileFile::new(&path, number, name)?.write(&path, FreerideProfile::NEW_PROFILE)?;
    }
    Ok(path)
}

/// Selecting a profile or writing a companion slot must leave an existing
/// profile intact, including a user's pre-existing unlocked cars.
pub fn ensure_profile(dir: &Path, number: u32, name: &str) -> Result<PathBuf, String> {
    ensure_profile_typed(dir, number, name).map_err(String::from)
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
    /// Typed variant of [`Self::open`] returning structured [`SaveGameError`] diagnostics.
    pub fn open_typed(dir: &Path, number: u32, name: &str) -> Result<Self, SaveGameError> {
        let path = binary_profile_path_typed(dir, number)?;
        let initial = ProfileFile::read(&path, number)?.map(|file| file.unlocks());
        Ok(Self {
            path,
            number,
            name: name.into(),
            initial,
        })
    }

    pub fn open(dir: &Path, number: u32, name: &str) -> Result<Self, String> {
        Self::open_typed(dir, number, name).map_err(String::from)
    }

    pub fn unlocks(&self) -> FreerideProfile {
        self.initial.unwrap_or(FreerideProfile::NEW_PROFILE)
    }

    /// Typed variant of [`Self::finish`] returning structured [`SaveGameError`] diagnostics.
    pub fn finish_typed(self, final_unlocks: FreerideProfile) -> Result<(), SaveGameError> {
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
                return Err(SaveGameError::Validation(format!(
                    "profile '{}' changed during gameplay",
                    self.path.display()
                )))
            }
        };
        file.write(&self.path, final_unlocks)
    }

    /// The caller samples the final profile after GarageGameDone, including
    /// on a failed mission. Re-read unrelated settings before writing.
    pub fn finish(self, final_unlocks: FreerideProfile) -> Result<(), String> {
        self.finish_typed(final_unlocks).map_err(String::from)
    }
}
