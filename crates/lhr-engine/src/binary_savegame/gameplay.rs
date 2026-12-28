//! Gameplay admission is separate from the on-disk codecs. Inspectors can
//! still decode a historic save whose mission can no longer resume from it.
#![forbid(unsafe_code)]

use super::{
    atomic_write_file, binary_slot_path, decode_binary_savegame_bytes, path_absent,
    profile::selected_profile, read_save_file, save_binary_slot, BinarySaveSnapshot,
};
use crate::campaign_missions::{script_owns_chapter, AutodromRaceState};
use crate::load_save_ui::ProfileFileHead;
pub use crate::save_profile::is_non_playable_scene;
use crate::save_profile::{self, GameSaveProfile, ACTIVE_PROFILE_FILE};
use std::fmt::Write as _;
use std::path::Path;

#[cfg(test)]
mod tests;

/// Result of comparing a validated save snapshot against the currently loaded scene,
/// distinguishing in-place state restore from an automatic cross-mission scene reload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreMissionCheck {
    SameMission,
    NeedsSceneReload { target_mission: String },
}

impl BinarySaveSnapshot {
    pub fn restores_championship(&self) -> bool {
        self.championship_active || self.mission_name.eq_ignore_ascii_case("championship")
    }

    /// Returns `true` when this binary snapshot carries serialized VM or world
    /// actor state (`VMS2`, `VMS1`, or `WRL1`) sufficient to resume a native
    /// `scene2.bin` VM chapter.
    pub fn has_vm_or_world_state(&self) -> bool {
        !self.extensions.vm_programs_full.is_empty()
            || !self.extensions.vm_programs.is_empty()
            || self.extensions.world_state.is_some()
    }

    pub fn validate_gameplay_restore(&self) -> Result<(), String> {
        let name = self.mission_name.trim();
        if is_non_playable_scene(name) {
            return Err(format!("cannot restore non-playable scene '{name}'"));
        }
        let circuit = AutodromRaceState::is_circuit_mission(name);
        if script_owns_chapter(name) && !circuit && !self.has_vm_or_world_state() {
            return Err(format!(
                "cannot restore '{name}' without its mission scripts or VM/world save state"
            ));
        }
        // A direct circuit (including pre-RAC1 saves) has no waiting script.
        // RAC2 can reconstruct START only while the driver is still racing.
        if let Some(race) = &self.extensions.race {
            if let Some(settings) = race.script {
                if !circuit
                    || self.restores_championship()
                    || self.player.health <= 0
                    || race.run.laps_done >= settings.laps
                {
                    return Err("cannot resume a suspended mission race from this save".into());
                }
                race.validate_round(false, self.championship_round)?;
            }
        }
        Ok(())
    }

    /// Validate that this snapshot is restorable and determine whether it can
    /// be restored in-place onto `active_mission` or requires reloading into
    /// `target_mission`.
    pub fn check_restore_mission(
        &self,
        active_mission: &str,
    ) -> Result<RestoreMissionCheck, String> {
        self.validate_gameplay_restore()?;
        let saved = self.mission_name.trim();
        let active = active_mission.trim();
        if !active.is_empty() && active.eq_ignore_ascii_case(saved) {
            Ok(RestoreMissionCheck::SameMission)
        } else {
            Ok(RestoreMissionCheck::NeedsSceneReload {
                target_mission: saved.to_string(),
            })
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum GameplaySave {
    Binary(Box<BinarySaveSnapshot>),
    Text(GameSaveProfile),
}

// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:389-405,506-514,789-806.
// The selected profile owns the filename. The number inside the save is
// the slot, so it cannot identify the owner of a shared text file.
// Bind the V1 payload and its owner in a single atomic write. Use the actual
// name bytes before the native terminator, independent of unlocks and settings.
fn mirror_header(owner: &ProfileFileHead) -> String {
    let mut header = format!("LHR_MIRROR_V1 {} ", owner.number);
    for byte in owner.name.iter().take_while(|&&byte| byte != 0) {
        write!(header, "{byte:02x}").expect("writing to a String");
    }
    header.push('\n');
    header
}

/// Slot 1 in the menu corresponds to native slot 000. Only a missing
/// primary permits a mirror. A broken or inaccessible save stays an error.
pub fn load_slot_one(dir: &Path, number: u32, name: &str) -> Result<Option<GameplaySave>, String> {
    let owner = selected_profile(dir, number, name)?;
    let slot = binary_slot_path(dir, number, 0)?;
    if let Some(bytes) = read_save_file(&slot)? {
        owner.ok_or_else(|| format!("missing profile for '{}'", slot.display()))?;
        let snapshot = decode_binary_savegame_bytes(&bytes)?;
        snapshot.validate_gameplay_restore()?;
        return Ok(Some(GameplaySave::Binary(Box::new(snapshot))));
    }
    let profile = if let Some(owner) = owner {
        let Some(bytes) = read_save_file(&slot.with_added_extension("lhrsave"))? else {
            return Ok(None);
        };
        let text = std::str::from_utf8(&bytes).map_err(|_| "invalid text save encoding")?;
        let body = text
            .strip_prefix(&mirror_header(&owner))
            .ok_or("text save does not belong to the selected profile")?;
        save_profile::parse_profile(body)?
    } else {
        // Pre-profile installations had only a single anonymous slot. Once
        // any native profile or explicit selection exists, even a fresh
        // profile zero must never adopt that unlabelled file.
        if number != 0
            || name != "Tommy"
            || !path_absent(&dir.join("savegame"))?
            || !path_absent(&dir.join(ACTIVE_PROFILE_FILE))?
        {
            return Ok(None);
        }
        let Some(profile) = save_profile::load_slot(dir, 1)? else {
            return Ok(None);
        };
        profile
    };
    if profile.slot != 1 {
        return Err("text save has the wrong slot number".into());
    }
    profile.validate_gameplay_restore()?;
    Ok(Some(GameplaySave::Text(profile)))
}

/// A failed primary must leave the previous mirror alone. A failed mirror
/// does not invalidate a successfully committed binary save.
pub fn save_slot_one(
    dir: &Path,
    number: u32,
    name: &str,
    snapshot: &BinarySaveSnapshot,
    profile: &GameSaveProfile,
) -> Result<(), String> {
    snapshot.validate_gameplay_restore()?;
    if profile.slot != 1 || profile.mission_name != snapshot.mission_name {
        return Err("text save does not match the binary slot".into());
    }
    let owner = selected_profile(dir, number, name)?;
    let slot = save_binary_slot(dir, number, name, 0, snapshot)?;
    let update_mirror = || -> Result<(), String> {
        let owner = match owner {
            Some(owner) => owner,
            None => selected_profile(dir, number, name)?.ok_or("missing saved profile")?,
        };
        let mut text = mirror_header(&owner);
        text.push_str(&save_profile::serialize_profile(profile));
        atomic_write_file(&slot.with_added_extension("lhrsave"), text.as_bytes())
    };
    if let Err(error) = update_mirror() {
        eprintln!(
            "Saved {} but could not update its mirror: {error}",
            slot.display()
        );
    }
    Ok(())
}
