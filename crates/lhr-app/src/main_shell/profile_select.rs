//! Native `savegame/mafiaNNN.sav` profile management, `DiskLoadSaveHost`, and
//! the interactive Main Menu Profile Selector (`GM_ProfileSelect`).

use crate::live_gameplay_host;
use std::path::PathBuf;
use winit::keyboard::KeyCode;

/// Safe filesystem + localized text database adapter implementing
/// [`lhr_engine::load_save_ui::LoadSaveHost`] for `parse_credits` and native
/// encrypted binary `savegame/mafiaNNN.sav` `GStream` I/O.
pub(crate) struct DiskLoadSaveHost<'a> {
    pub(crate) base_dir: &'a std::path::Path,
    pub(crate) text_db: Option<&'a lhr_assets::TextDb>,
}

impl<'a> DiskLoadSaveHost<'a> {
    fn resolve(&self, rel: &str) -> PathBuf {
        self.base_dir.join(rel.replace('\\', "/"))
    }
}

impl lhr_engine::load_save_ui::LoadSaveHost for DiskLoadSaveHost<'_> {
    fn ensure_dir(&mut self, dir: &str) {
        let _ = std::fs::create_dir_all(self.resolve(dir));
    }

    fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.resolve(path)).ok()
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> bool {
        let full = self.resolve(path);
        if let Some(parent) = full.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return false;
            }
        }
        std::fs::write(full, data).is_ok()
    }

    fn remove_file(&mut self, path: &str) -> bool {
        std::fs::remove_file(self.resolve(path)).is_ok()
    }

    fn dta_read_file(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }

    fn text_db_get_or_none(&self, id: u32) -> Option<String> {
        if id == 0 {
            return None;
        }
        self.text_db.and_then(|db| db.get(id)).map(str::to_string)
    }

    fn text_db_load(&mut self, _path: &str) {}
    fn text_db_unload(&mut self) {}
    fn indicators_destroy(&mut self) {}
    fn indicators_language_select(&mut self, _language: u32) {}
    fn indicators_play_time(&self) -> u32 {
        0
    }
    fn indicators_radar_add_car(
        &mut self,
        _actor_id: lhr_engine::load_save_ui::ActorId,
        _color: u32,
    ) {
    }
    fn indicators_radar_remove_car(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn indicators_fade_in_out(&mut self, _fade_in: bool, _duration_ms: u32, _color: u32) {}
    fn indicators_load_font(&mut self, _credits: bool, _mode: u32) {}
    fn indicators_out_text(&mut self, _params: &lhr_engine::load_save_ui::TextDrawParams) {}
    fn indicators_out_text_scaled(&mut self, _params: &lhr_engine::load_save_ui::TextDrawParams) {}
    fn indicators_screen_scale(&self) -> lhr_engine::load_save_ui::Vec2 {
        [1.0, 1.0]
    }
    fn indicators_left_margin(&self) -> lhr_engine::load_save_ui::Vec2 {
        [0.0, 0.0]
    }
    fn unload_materials(&mut self) {}
    fn controls_clear(&mut self) {}
    fn controls_set(&mut self, _index: usize, _binding: &lhr_engine::load_save_ui::ControlBinding) {
    }
    fn controls_set_mouse_scale(&mut self, _x: i32, _y: i32, _z: i32) {}
    fn sound_available(&self) -> bool {
        false
    }
    fn sound_set_volume(&mut self, _volume: f32) {}
    fn music_set_volume(&mut self) {}
    fn vehicle_set_sound_volume(&mut self, _volume: f32) {}
    fn car_set_force_feedback(&mut self, _params: &lhr_engine::load_save_ui::ForceFeedbackParams) {}
    fn igraph_set_gamma_ramp(&mut self, _ramp: &lhr_engine::load_save_ui::GammaRamp, _flags: u32) {}
    fn igraph_process_win_messages(&mut self) {}
    fn igraph_update_mouse_data(&mut self) {}
    fn igraph_update_keyboard_data(&mut self) {}
    fn igraph_read_key(&mut self) -> u32 {
        0
    }
    fn igraph_get_timer(&mut self, _min_ms: i32, _max_ms: i32) -> i32 {
        16
    }
    fn igraph_begin_frame_clear_blend(&mut self) {}
    fn igraph_end_and_present(&mut self) {}
    fn car_db_init(&mut self) {}
    fn car_db_close(&mut self) {}
    fn car_db_load_details(&mut self) {}
    fn car_db_unload_details(&mut self) {}
    fn car_db_repair_index(&self, _car: &mut u32) {}
    fn car_db_get_car_params(&self, _car: u32) -> (bool, u32, u32, u32) {
        (false, 0, 0, 0)
    }
    fn car_db_get_car_model(&self, _car: u32, _second: bool) -> Option<String> {
        None
    }
    fn car_db_get_idx_by_model(&self, _model: &str) -> u32 {
        0
    }
    fn car_db_get_id_by_actor(&self, _actor_id: lhr_engine::load_save_ui::ActorId) -> u32 {
        0
    }
    fn car_db_get_race_cars(&self, _car: u32) -> u32 {
        0
    }
    fn car_db_get_steal_mask(&self, _car: u32) -> u32 {
        0
    }
    fn racing_load_replay(&mut self, _data: &[u8]) {}
    fn local_system_time(&self) -> lhr_engine::load_save_ui::LocalDateTime {
        lhr_engine::load_save_ui::LocalDateTime::default()
    }
    fn execute_profile_select_menu(
        &mut self,
        _profiles: &[lhr_engine::load_save_ui::ProfileFileHead],
    ) -> lhr_engine::load_save_ui::ProfileMenuResult {
        lhr_engine::load_save_ui::ProfileMenuResult {
            choice: lhr_engine::load_save_ui::PROFILESELECT_QUIT,
            selected_index: None,
        }
    }
    fn execute_garage_end_of_mission_menu(
        &mut self,
        _items: &[lhr_engine::load_save_ui::GarageItem],
        _discard: &mut Vec<usize>,
        _mission_cars: Option<&[lhr_engine::load_save_ui::ActorId]>,
    ) {
    }
    fn execute_garage_manager_menu(
        &mut self,
        _items: &[lhr_engine::load_save_ui::GarageItem],
        _destroy: &mut Vec<usize>,
        _active: &mut u32,
        _cant_get_out: Option<lhr_engine::load_save_ui::ActorId>,
    ) -> i32 {
        lhr_engine::load_save_ui::GARAGEMANAGER_DONE
    }
    fn execute_garage_summary_menu(&mut self, _added: &[u32], _removed: &[u32]) {}
    fn mission_name(&self) -> String {
        String::new()
    }
    fn mission_is_game_initialized(&self) -> bool {
        false
    }
    fn mission_is_passed(&self) -> bool {
        false
    }
    fn mission_game_done(&mut self) {}
    fn mission_game_init(&mut self) {}
    fn mission_game_change_act_state(&mut self) {}
    fn mission_close(&mut self) {}
    fn mission_open(&mut self, _name: &str, _flag1: bool, _param: u32, _flag2: bool) {}
    fn mission_load_collision(&mut self, _klz_path: &str, _flag: bool) {}
    fn mission_global_program_run(&mut self, _name: &str) {}
    fn mission_game_save_get_size(&self, _full: bool) -> u32 {
        0
    }
    fn mission_game_save(&self, _full: bool) -> Vec<u8> {
        Vec::new()
    }
    fn mission_game_load_before(&mut self, _data: &[u8]) {}
    fn mission_game_load(&mut self, _data: &[u8]) {}
    fn mission_player_energy(&self) -> Option<(f32, f32, bool)> {
        None
    }
    fn mission_has_player(&self) -> bool {
        false
    }
    fn mission_set_player(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn ai_groups_size(&self) -> u32 {
        0
    }
    fn ai_groups_save(&self) -> Vec<u8> {
        Vec::new()
    }
    fn ai_groups_load(&mut self, _data: &[u8]) {}
    fn ai_follow_size(&self) -> u32 {
        0
    }
    fn ai_follow_save(&self) -> Vec<u8> {
        Vec::new()
    }
    fn ai_follow_load(&mut self, _data: &[u8]) {}
    fn scene_find_frame(&self, _name: &str) -> Option<lhr_engine::load_save_ui::SceneFrameInfo> {
        None
    }
    fn scene_find_child_frame(
        &self,
        _name: &str,
    ) -> Option<lhr_engine::load_save_ui::SceneFrameInfo> {
        None
    }
    fn mission_actors(&self) -> Vec<lhr_engine::load_save_ui::ActorInfo> {
        Vec::new()
    }
    fn mission_global_actors(&self) -> Vec<lhr_engine::load_save_ui::ActorId> {
        Vec::new()
    }
    fn mission_carried_actors(&self) -> Vec<lhr_engine::load_save_ui::ActorId> {
        Vec::new()
    }
    fn mission_active_actors(&self) -> Vec<lhr_engine::load_save_ui::ActorId> {
        Vec::new()
    }
    fn mission_inactive_actors(&self) -> Vec<lhr_engine::load_save_ui::ActorId> {
        Vec::new()
    }
    fn mission_remove_active_actor(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn mission_remove_inactive_actor(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn mission_push_inactive_actor(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn mission_invalidate_actor(
        &mut self,
        _actor_id: lhr_engine::load_save_ui::ActorId,
        _flag: bool,
    ) {
    }
    fn mission_is_own_actor(&self, _actor_id: lhr_engine::load_save_ui::ActorId) -> bool {
        false
    }
    fn mission_unload_actor(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId) {}
    fn mission_frm_act_buff_get_actor(
        &mut self,
        _model_name: &str,
        _actor_type: i32,
    ) -> Option<lhr_engine::load_save_ui::ActorId> {
        None
    }
    fn mission_frm_act_buff_store_actor(
        &mut self,
        _actor_id: lhr_engine::load_save_ui::ActorId,
        _flag: bool,
    ) {
    }
    fn mission_create_and_init_actor(
        &mut self,
        _actor_type: i32,
        _frame_name: &str,
        _model_name: &str,
        _add_to_garage: bool,
    ) -> Option<lhr_engine::load_save_ui::ActorId> {
        None
    }
    fn mission_spawn_garage_car(
        &mut self,
        _slot: usize,
        _model_name: &str,
        _level: u32,
        _park_frame: &lhr_engine::load_save_ui::SceneFrameInfo,
    ) -> Option<lhr_engine::load_save_ui::ActorId> {
        None
    }
    fn mission_reuse_garage_car(
        &mut self,
        _actor_id: lhr_engine::load_save_ui::ActorId,
        _slot: usize,
        _park_frame: &lhr_engine::load_save_ui::SceneFrameInfo,
    ) {
    }
    fn mission_spawn_freeride_actors(
        &mut self,
        _car_model: &str,
        _start_frame: Option<lhr_engine::load_save_ui::SceneFrameInfo>,
        _roof_off: bool,
    ) {
    }
    fn actor_info(
        &self,
        _actor_id: lhr_engine::load_save_ui::ActorId,
    ) -> Option<lhr_engine::load_save_ui::ActorInfo> {
        None
    }
    fn actor_save_get_size(&self, _actor_id: lhr_engine::load_save_ui::ActorId) -> u32 {
        0
    }
    fn actor_save(&self, _actor_id: lhr_engine::load_save_ui::ActorId) -> Vec<u8> {
        Vec::new()
    }
    fn actor_load_guid(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId, _data: &[u8]) {}
    fn actor_load(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId, _data: &[u8]) {}
    fn actor_set_temporary(&mut self, _actor_id: lhr_engine::load_save_ui::ActorId, _temp: bool) {}
    fn actor_human_from_car(
        &mut self,
        _human_id: lhr_engine::load_save_ui::ActorId,
        _car_id: lhr_engine::load_save_ui::ActorId,
    ) {
    }
    fn actor_deactivate_and_hide_car(&mut self, _car_id: lhr_engine::load_save_ui::ActorId) {}
    fn actor_game_done_and_release(&mut self, _car_id: lhr_engine::load_save_ui::ActorId) {}
}

/// Selecting an existing profile leaves its unlocks and native settings intact.
pub(crate) fn write_native_profile_sav(
    base_dir: &std::path::Path,
    profile_number: u32,
    profile_name: &str,
) -> Result<PathBuf, String> {
    if profile_name.trim().is_empty() {
        return Err("Profile name must not be empty".into());
    }
    lhr_engine::binary_savegame::profile::ensure_profile(base_dir, profile_number, profile_name)
}

fn sanitize_profile_name_text(raw: &str) -> String {
    let max_bytes = lhr_engine::load_save_ui::PROFILE_NAME_LENGTH;
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if !is_allowed_profile_name_char(ch) {
            continue;
        }
        if out.len() + ch.len_utf8() > max_bytes {
            break;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

fn is_allowed_profile_name_char(ch: char) -> bool {
    !ch.is_control() && (ch.is_alphanumeric() || matches!(ch, ' ' | '-' | '_' | '.' | '\''))
}

fn rename_native_profile_sav(
    base_dir: &std::path::Path,
    profile_number: u32,
    new_name: &str,
) -> Result<PathBuf, String> {
    use lhr_engine::load_save_ui::{
        GStream, ProfileFileHead, PROFILE_HEAD_BYTES, PROFILE_MAGIC, PROFILE_NAME_LENGTH,
        PROFILE_VERSION, STREAM_HEAD_BYTES,
    };

    let clean_name = sanitize_profile_name_text(new_name);
    if clean_name.is_empty() {
        return Err("Název profilu nesmí být prázdný".into());
    }
    let path = lhr_engine::binary_savegame::binary_profile_path(base_dir, profile_number)?;
    if !path.exists() {
        return write_native_profile_sav(base_dir, profile_number, &clean_name);
    }
    let raw = std::fs::read(&path)
        .map_err(|err| format!("Nepodařilo se přečíst profil '{}': {err}", path.display()))?;
    if raw.len() < STREAM_HEAD_BYTES + PROFILE_HEAD_BYTES
        || !(raw.len() - STREAM_HEAD_BYTES).is_multiple_of(4)
    {
        return Err(format!("Poškozený soubor profilu '{}'", path.display()));
    }
    let mut header = [0u8; STREAM_HEAD_BYTES];
    header.copy_from_slice(&raw[..STREAM_HEAD_BYTES]);
    let mut dec_stream = GStream::new();
    dec_stream.set_params(PROFILE_MAGIC, true, false);
    let mut payload = raw[STREAM_HEAD_BYTES..].to_vec();
    dec_stream.decrypt_in_place(&mut payload);

    let mut head = ProfileFileHead::from_bytes(&payload)
        .ok_or_else(|| format!("Neplatná hlavička profilu '{}'", path.display()))?;
    if head.magic != PROFILE_MAGIC
        || head.version != PROFILE_VERSION
        || head.number != profile_number
    {
        return Err(format!("Neplatná hlavička profilu '{}'", path.display()));
    }
    head.name.fill(0);
    let name_bytes = clean_name.as_bytes();
    let copy_len = name_bytes.len().min(PROFILE_NAME_LENGTH);
    head.name[..copy_len].copy_from_slice(&name_bytes[..copy_len]);
    payload[..PROFILE_HEAD_BYTES].copy_from_slice(&head.to_bytes());

    let mut enc_stream = GStream::new();
    enc_stream.set_params(PROFILE_MAGIC, true, false);
    let _ = enc_stream.open_write();
    enc_stream.crypt_in_place(&mut payload);

    let mut out = Vec::with_capacity(STREAM_HEAD_BYTES + payload.len());
    out.extend_from_slice(&header);
    out.extend_from_slice(&payload);
    std::fs::write(&path, &out)
        .map_err(|err| format!("Nepodařilo se uložit profil '{}': {err}", path.display()))?;
    Ok(path)
}

fn remove_file_if_present(path: &std::path::Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("Nepodařilo se smazat '{}': {err}", path.display())),
    }
}

pub(crate) fn delete_native_profile_files(
    base_dir: &std::path::Path,
    profile_number: u32,
) -> Result<(), String> {
    let sav_path = lhr_engine::binary_savegame::binary_profile_path(base_dir, profile_number)?;
    for slot in 0..lhr_engine::load_save_ui::PROFILE_SAVE_FILES as u32 {
        let _ = lhr_engine::save_profile::delete_profile_save_slot(base_dir, profile_number, slot)?;
        let slot_path =
            lhr_engine::binary_savegame::binary_slot_path(base_dir, profile_number, slot)?;
        remove_file_if_present(&slot_path.with_added_extension("lhrsave"))?;
    }
    let legacy_profile_txt = base_dir.join(format!("profile_{profile_number:03}.txt"));
    remove_file_if_present(&legacy_profile_txt)?;
    let profile_txt = base_dir.join("profile.txt");
    if let Ok(contents) = std::fs::read_to_string(&profile_txt) {
        let first_line = contents.lines().next().map(str::trim).unwrap_or("");
        if first_line == profile_number.to_string() {
            remove_file_if_present(&profile_txt)?;
        }
    }
    remove_file_if_present(&sav_path)?;
    Ok(())
}

pub(crate) fn read_native_profile_sav(
    base_dir: &std::path::Path,
    profile_number: u32,
) -> Option<lhr_engine::load_save_ui::ProfileFileHead> {
    lhr_engine::binary_savegame::profile::read_profile_head(base_dir, profile_number)
        .ok()
        .flatten()
}

/// Discover all valid encrypted `savegame/mafiaNNN.sav` profiles in `base_dir`.
pub(crate) fn discover_native_profiles(
    base_dir: &std::path::Path,
) -> Vec<lhr_engine::load_save_ui::ProfileFileHead> {
    let mut found = Vec::new();
    for number in 0..lhr_engine::load_save_ui::MAX_PROFILES as u32 {
        if let Some(head) = read_native_profile_sav(base_dir, number) {
            found.push(head);
        }
    }
    found
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ProfileNameEditKind {
    Create,
    Rename { profile_index: usize },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ProfileNameEdit {
    pub(crate) kind: ProfileNameEditKind,
    pub(crate) buffer: String,
}

/// Interactive Main Menu Profile Selector (`GM_ProfileSelect`) backed by native
/// encrypted `savegame/mafiaNNN.sav` binary files.
#[derive(Clone, Debug)]
pub(crate) struct ProfileSelectState {
    pub(crate) profiles: Vec<(u32, String)>,
    pub(crate) selected_index: usize,
    pub(crate) active_profile_number: u32,
    pub(crate) active_profile_name: String,
    pub(crate) name_edit: Option<ProfileNameEdit>,
    pub(crate) confirm_delete: Option<usize>,
    pub(crate) status_message: Option<String>,
}

impl ProfileSelectState {
    const DEFAULT_NAMES: [&'static str; 3] = ["Tommy", "Salieri", "Paulie"];

    pub(crate) fn open(save_dir: &std::path::Path, game_root: Option<&std::path::Path>) -> Self {
        let max_profiles = lhr_engine::load_save_ui::MAX_PROFILES;
        let mut profiles: Vec<(u32, String)> = Vec::new();
        for head in discover_native_profiles(save_dir) {
            let name = head.name_str();
            if !name.trim().is_empty() && profiles.len() < max_profiles {
                profiles.push((head.number, name));
            }
        }
        if let Some(root) = game_root {
            for head in discover_native_profiles(root) {
                let name = head.name_str();
                if !name.trim().is_empty()
                    && profiles.len() < max_profiles
                    && !profiles
                        .iter()
                        .any(|(_, existing)| existing.eq_ignore_ascii_case(&name))
                {
                    let next_num = Self::next_free_number(&profiles);
                    if (next_num as usize) < max_profiles {
                        profiles.push((next_num, name));
                    }
                }
            }
        }
        for preset in Self::DEFAULT_NAMES {
            if profiles.len() < max_profiles
                && !profiles
                    .iter()
                    .any(|(_, existing)| existing.eq_ignore_ascii_case(preset))
            {
                let next_num = Self::next_free_number(&profiles);
                if (next_num as usize) < max_profiles {
                    profiles.push((next_num, preset.to_string()));
                }
            }
        }
        profiles.sort_by_key(|(num, _)| *num);
        let persisted = live_gameplay_host::load_active_profile(save_dir);
        let selected_index = persisted
            .as_ref()
            .and_then(|(num, name)| {
                profiles
                    .iter()
                    .position(|(n, nm)| *n == *num && nm.eq_ignore_ascii_case(name))
                    .or_else(|| profiles.iter().position(|(n, _)| *n == *num))
                    .or_else(|| {
                        profiles
                            .iter()
                            .position(|(_, nm)| nm.eq_ignore_ascii_case(name))
                    })
            })
            .unwrap_or(0);
        let (active_profile_number, active_profile_name) = profiles
            .get(selected_index)
            .cloned()
            .or_else(|| profiles.first().cloned())
            .unwrap_or_else(|| (0, "Tommy".to_string()));
        Self {
            profiles,
            selected_index,
            active_profile_number,
            active_profile_name,
            name_edit: None,
            confirm_delete: None,
            status_message: None,
        }
    }

    fn next_free_number(profiles: &[(u32, String)]) -> u32 {
        let mut n = 0u32;
        while profiles.iter().any(|(num, _)| *num == n) {
            n = n.saturating_add(1);
        }
        n
    }

    fn row_count(&self) -> usize {
        self.profiles.len() + 1 // +1 for "+ Nový profil..."
    }

    pub(crate) fn is_editing_name(&self) -> bool {
        self.name_edit.is_some()
    }

    fn begin_create_profile(&mut self) {
        self.confirm_delete = None;
        let max_profiles = lhr_engine::load_save_ui::MAX_PROFILES;
        if self.profiles.len() >= max_profiles {
            self.status_message = Some(format!("Maximální počet profilů ({max_profiles}) dosažen"));
            return;
        }
        self.status_message = None;
        self.name_edit = Some(ProfileNameEdit {
            kind: ProfileNameEditKind::Create,
            buffer: String::new(),
        });
    }

    fn begin_rename_selected(&mut self) {
        self.confirm_delete = None;
        let Some((_, current_name)) = self.profiles.get(self.selected_index) else {
            self.status_message = Some("Vyber profil k přejmenování".to_string());
            return;
        };
        self.status_message = None;
        self.name_edit = Some(ProfileNameEdit {
            kind: ProfileNameEditKind::Rename {
                profile_index: self.selected_index,
            },
            buffer: current_name.clone(),
        });
    }

    fn begin_delete_selected(&mut self) {
        if self.selected_index >= self.profiles.len() {
            self.confirm_delete = None;
            self.status_message = Some("Vyber profil ke smazání".to_string());
            return;
        }
        if self.profiles.len() <= 1 {
            self.confirm_delete = None;
            self.status_message = Some("Poslední profil nelze smazat".to_string());
            return;
        }
        let name = self.profiles[self.selected_index].1.clone();
        self.confirm_delete = Some(self.selected_index);
        self.status_message = Some(format!(
            "Opravdu smazat profil '{name}'? [Enter/Y = Ano, Esc = Ne]"
        ));
    }

    fn cancel_delete_confirmation(&mut self) {
        if self.confirm_delete.take().is_some() {
            self.status_message = Some("Smazání profilu zrušeno".to_string());
        }
    }

    pub(crate) fn push_name_text(&mut self, text: &str) -> bool {
        let Some(edit) = self.name_edit.as_mut() else {
            return false;
        };
        let max_bytes = lhr_engine::load_save_ui::PROFILE_NAME_LENGTH;
        let mut changed = false;
        for ch in text.chars() {
            if !is_allowed_profile_name_char(ch) {
                continue;
            }
            if edit.buffer.len() + ch.len_utf8() > max_bytes {
                break;
            }
            edit.buffer.push(ch);
            changed = true;
        }
        if changed {
            self.status_message = None;
        }
        changed
    }

    fn pop_name_char(&mut self) -> bool {
        let Some(edit) = self.name_edit.as_mut() else {
            return false;
        };
        let popped = edit.buffer.pop().is_some();
        if popped {
            self.status_message = None;
        }
        popped
    }

    fn cancel_name_edit(&mut self) {
        if let Some(edit) = self.name_edit.take() {
            self.status_message = Some(match edit.kind {
                ProfileNameEditKind::Create => "Vytváření profilu zrušeno".to_string(),
                ProfileNameEditKind::Rename { .. } => "Přejmenování profilu zrušeno".to_string(),
            });
        }
    }

    pub(crate) fn create_new_profile(
        &mut self,
        save_dir: &std::path::Path,
    ) -> Result<(u32, String), String> {
        self.create_new_profile_with_name(save_dir, "")
    }

    fn create_new_profile_with_name(
        &mut self,
        save_dir: &std::path::Path,
        raw_name: &str,
    ) -> Result<(u32, String), String> {
        let max_profiles = lhr_engine::load_save_ui::MAX_PROFILES;
        if self.profiles.len() >= max_profiles {
            return Err(format!("Maximální počet profilů ({max_profiles}) dosažen"));
        }
        let number = Self::next_free_number(&self.profiles);
        if number as usize >= max_profiles {
            return Err(format!("Maximální počet profilů ({max_profiles}) dosažen"));
        }
        let cleaned = sanitize_profile_name_text(raw_name);
        let name = if cleaned.is_empty() {
            format!("Mafián {}", number + 1)
        } else {
            cleaned
        };
        if self
            .profiles
            .iter()
            .any(|(_, existing)| existing.eq_ignore_ascii_case(&name))
        {
            return Err(format!("Profil '{name}' již existuje"));
        }
        let _ = write_native_profile_sav(save_dir, number, &name)?;
        live_gameplay_host::save_active_profile(save_dir, number, &name)?;
        self.profiles.push((number, name.clone()));
        self.selected_index = self.profiles.len().saturating_sub(1);
        self.active_profile_number = number;
        self.active_profile_name = name.clone();
        self.status_message = Some(format!("Profil '{name}' vytvořen"));
        Ok((number, name))
    }

    fn rename_profile(
        &mut self,
        save_dir: &std::path::Path,
        profile_index: usize,
        raw_name: &str,
    ) -> Result<(u32, String), String> {
        let Some(&(number, _)) = self.profiles.get(profile_index) else {
            return Err("Vybraný profil neexistuje".into());
        };
        let name = sanitize_profile_name_text(raw_name);
        if name.is_empty() {
            return Err("Název profilu nesmí být prázdný".into());
        }
        if self
            .profiles
            .iter()
            .enumerate()
            .any(|(idx, (_, existing))| {
                idx != profile_index && existing.eq_ignore_ascii_case(&name)
            })
        {
            return Err(format!("Profil '{name}' již existuje"));
        }
        let _ = rename_native_profile_sav(save_dir, number, &name)?;
        self.profiles[profile_index].1 = name.clone();
        if number == self.active_profile_number {
            self.active_profile_name = name.clone();
            let _ = live_gameplay_host::save_active_profile(save_dir, number, &name)?;
        }
        self.status_message = Some(format!("Profil přejmenován na '{name}'"));
        Ok((number, name))
    }

    fn delete_selected_profile(
        &mut self,
        save_dir: &std::path::Path,
    ) -> Result<(u32, String), String> {
        if self.selected_index >= self.profiles.len() {
            return Err("Vyber profil ke smazání".into());
        }
        if self.profiles.len() <= 1 {
            return Err("Poslední profil nelze smazat".into());
        }
        let (number, name) = self.profiles[self.selected_index].clone();
        delete_native_profile_files(save_dir, number)?;
        self.profiles.remove(self.selected_index);
        self.selected_index = self
            .selected_index
            .min(self.profiles.len().saturating_sub(1));
        if number == self.active_profile_number
            || live_gameplay_host::load_active_profile(save_dir)
                .is_some_and(|(active_num, _)| active_num == number)
        {
            if let Some((next_num, next_name)) = self.profiles.get(self.selected_index).cloned() {
                self.active_profile_number = next_num;
                self.active_profile_name = next_name.clone();
                let _ = live_gameplay_host::save_active_profile(save_dir, next_num, &next_name);
            }
        }
        self.status_message = Some(format!("Profil '{name}' smazán"));
        Ok((number, name))
    }

    fn confirm_name_edit(&mut self, save_dir: &std::path::Path) {
        let Some(edit) = self.name_edit.take() else {
            return;
        };
        let result = match edit.kind {
            ProfileNameEditKind::Create => {
                self.create_new_profile_with_name(save_dir, &edit.buffer)
            }
            ProfileNameEditKind::Rename { profile_index } => {
                self.rename_profile(save_dir, profile_index, &edit.buffer)
            }
        };
        if let Err(err) = result {
            self.status_message = Some(err);
            self.name_edit = Some(edit);
        }
    }

    fn select_current(&mut self, save_dir: &std::path::Path) -> Result<(u32, String), String> {
        if self.selected_index >= self.profiles.len() {
            return self.create_new_profile(save_dir);
        }
        let (number, name) = self.profiles[self.selected_index].clone();
        let _ = write_native_profile_sav(save_dir, number, &name)?;
        live_gameplay_host::save_active_profile(save_dir, number, &name)?;
        self.active_profile_number = number;
        self.active_profile_name = name.clone();
        self.status_message = None;
        Ok((number, name))
    }

    pub(crate) fn to_overlay(&self) -> lhr_engine::session_hud_overlay::PauseMenuOverlay {
        if let Some(edit) = &self.name_edit {
            let (title, input_row, confirm_row) = match edit.kind {
                ProfileNameEditKind::Create => {
                    let preview = if edit.buffer.is_empty() {
                        let next_num = Self::next_free_number(&self.profiles) + 1;
                        format!("Název: _ (Enter = Mafián {next_num})")
                    } else {
                        format!("Název: {}_", edit.buffer)
                    };
                    (
                        "NOVÝ PROFIL — ZADEJTE NÁZEV".to_string(),
                        preview,
                        "[Enter] Vytvořit profil".to_string(),
                    )
                }
                ProfileNameEditKind::Rename { .. } => (
                    "PŘEJMENOVAT PROFIL".to_string(),
                    format!("Nový název: {}_", edit.buffer),
                    "[Enter] Uložit název".to_string(),
                ),
            };
            let base_hint = "Pište název (ASCII/ČJ)  |  Backspace: Smazat znak  |  Enter: Potvrdit  |  Esc: Zrušit";
            let footer_hint = if let Some(msg) = &self.status_message {
                format!("{msg}  |  {base_hint}")
            } else {
                base_hint.to_string()
            };
            return lhr_engine::session_hud_overlay::PauseMenuOverlay {
                title,
                selected_index: 0,
                items: vec![input_row, confirm_row, "[Esc] Zrušit".to_string()],
                footer_hint,
            };
        }
        let mut items: Vec<String> = self
            .profiles
            .iter()
            .map(|(num, name)| {
                if *num == self.active_profile_number {
                    format!("{name} [AKTIVNÍ] (mafia{num:03}.sav)")
                } else {
                    format!("{name} (mafia{num:03}.sav)")
                }
            })
            .collect();
        items.push("Nový profil...".to_string());
        let base_hint =
            "Šipky: Výběr  |  Enter: Aktivovat  |  N: Nový  |  F2: Přejmenovat  |  Del: Smazat  |  Esc: Zpět";
        let footer_hint = if self.confirm_delete.is_some() {
            self.status_message
                .clone()
                .unwrap_or_else(|| "Opravdu smazat profil? [Enter/Y = Ano, Esc = Ne]".to_string())
        } else if let Some(msg) = &self.status_message {
            format!("{msg}  |  {base_hint}")
        } else {
            base_hint.to_string()
        };
        lhr_engine::session_hud_overlay::PauseMenuOverlay {
            title: "VÝBĚR PROFILU".to_string(),
            selected_index: self.selected_index.min(items.len().saturating_sub(1)),
            items,
            footer_hint,
        }
    }
}

/// Outcome of feeding a key into the Profile Selector (`MenuShellPhase::ProfileSelect`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ProfileSelectKeyOutcome {
    RefreshOverlay,
    Selected { number: u32, name: String },
    CloseToMainMenu,
}

fn fallback_char_for_profile_keycode(code: KeyCode) -> Option<char> {
    match code {
        KeyCode::KeyA => Some('a'),
        KeyCode::KeyB => Some('b'),
        KeyCode::KeyC => Some('c'),
        KeyCode::KeyD => Some('d'),
        KeyCode::KeyE => Some('e'),
        KeyCode::KeyF => Some('f'),
        KeyCode::KeyG => Some('g'),
        KeyCode::KeyH => Some('h'),
        KeyCode::KeyI => Some('i'),
        KeyCode::KeyJ => Some('j'),
        KeyCode::KeyK => Some('k'),
        KeyCode::KeyL => Some('l'),
        KeyCode::KeyM => Some('m'),
        KeyCode::KeyN => Some('n'),
        KeyCode::KeyO => Some('o'),
        KeyCode::KeyP => Some('p'),
        KeyCode::KeyQ => Some('q'),
        KeyCode::KeyR => Some('r'),
        KeyCode::KeyS => Some('s'),
        KeyCode::KeyT => Some('t'),
        KeyCode::KeyU => Some('u'),
        KeyCode::KeyV => Some('v'),
        KeyCode::KeyW => Some('w'),
        KeyCode::KeyX => Some('x'),
        KeyCode::KeyY => Some('y'),
        KeyCode::KeyZ => Some('z'),
        KeyCode::Digit0 => Some('0'),
        KeyCode::Digit1 => Some('1'),
        KeyCode::Digit2 => Some('2'),
        KeyCode::Digit3 => Some('3'),
        KeyCode::Digit4 => Some('4'),
        KeyCode::Digit5 => Some('5'),
        KeyCode::Digit6 => Some('6'),
        KeyCode::Digit7 => Some('7'),
        KeyCode::Digit8 => Some('8'),
        KeyCode::Digit9 => Some('9'),
        KeyCode::Space => Some(' '),
        KeyCode::Minus => Some('-'),
        KeyCode::Period => Some('.'),
        _ => None,
    }
}

pub(crate) fn handle_profile_select_key_input(
    profile_state: &mut ProfileSelectState,
    save_dir: &std::path::Path,
    code: KeyCode,
    typed_text: Option<&str>,
) -> ProfileSelectKeyOutcome {
    if profile_state.is_editing_name() {
        match code {
            KeyCode::Escape => {
                profile_state.cancel_name_edit();
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                profile_state.confirm_name_edit(save_dir);
            }
            KeyCode::Backspace => {
                let _ = profile_state.pop_name_char();
            }
            _ => {
                if let Some(text) = typed_text {
                    let _ = profile_state.push_name_text(text);
                } else if let Some(ch) = fallback_char_for_profile_keycode(code) {
                    let mut buf = [0u8; 4];
                    let _ = profile_state.push_name_text(ch.encode_utf8(&mut buf));
                }
            }
        }
        return ProfileSelectKeyOutcome::RefreshOverlay;
    }

    if let Some(pending_idx) = profile_state.confirm_delete {
        let count = profile_state.row_count().max(1);
        let typed_yes = typed_text.is_some_and(|t| t.trim().eq_ignore_ascii_case("y"));
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::KeyY => {
                profile_state.selected_index = pending_idx;
                profile_state.confirm_delete = None;
                if let Err(error) = profile_state.delete_selected_profile(save_dir) {
                    profile_state.status_message = Some(error);
                }
            }
            _ if typed_yes => {
                profile_state.selected_index = pending_idx;
                profile_state.confirm_delete = None;
                if let Err(error) = profile_state.delete_selected_profile(save_dir) {
                    profile_state.status_message = Some(error);
                }
            }
            KeyCode::Escape | KeyCode::KeyN => {
                profile_state.cancel_delete_confirmation();
            }
            KeyCode::ArrowUp | KeyCode::KeyW => {
                profile_state.confirm_delete = None;
                profile_state.selected_index = (profile_state.selected_index + count - 1) % count;
                profile_state.status_message = None;
            }
            KeyCode::ArrowDown | KeyCode::KeyS => {
                profile_state.confirm_delete = None;
                profile_state.selected_index = (profile_state.selected_index + 1) % count;
                profile_state.status_message = None;
            }
            KeyCode::Delete => {}
            _ => {
                profile_state.cancel_delete_confirmation();
            }
        }
        return ProfileSelectKeyOutcome::RefreshOverlay;
    }

    let count = profile_state.row_count().max(1);
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            profile_state.selected_index = (profile_state.selected_index + count - 1) % count;
            profile_state.status_message = None;
            ProfileSelectKeyOutcome::RefreshOverlay
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            profile_state.selected_index = (profile_state.selected_index + 1) % count;
            profile_state.status_message = None;
            ProfileSelectKeyOutcome::RefreshOverlay
        }
        KeyCode::KeyN => {
            profile_state.begin_create_profile();
            ProfileSelectKeyOutcome::RefreshOverlay
        }
        KeyCode::F2 | KeyCode::KeyR => {
            profile_state.begin_rename_selected();
            ProfileSelectKeyOutcome::RefreshOverlay
        }
        KeyCode::Delete => {
            profile_state.begin_delete_selected();
            ProfileSelectKeyOutcome::RefreshOverlay
        }
        KeyCode::Enter | KeyCode::NumpadEnter => {
            if profile_state.selected_index >= profile_state.profiles.len() {
                profile_state.begin_create_profile();
                return ProfileSelectKeyOutcome::RefreshOverlay;
            }
            match profile_state.select_current(save_dir) {
                Ok((number, name)) => ProfileSelectKeyOutcome::Selected { number, name },
                Err(error) => {
                    eprintln!("Nepodařilo se uložit profil: {error}");
                    profile_state.status_message = Some(error);
                    ProfileSelectKeyOutcome::RefreshOverlay
                }
            }
        }
        KeyCode::Escape | KeyCode::KeyP | KeyCode::Digit0 => {
            ProfileSelectKeyOutcome::CloseToMainMenu
        }
        _ => ProfileSelectKeyOutcome::RefreshOverlay,
    }
}

#[cfg(test)]
pub(crate) fn handle_profile_select_key(
    profile_state: &mut ProfileSelectState,
    save_dir: &std::path::Path,
    code: KeyCode,
) -> ProfileSelectKeyOutcome {
    handle_profile_select_key_input(profile_state, save_dir, code, None)
}
