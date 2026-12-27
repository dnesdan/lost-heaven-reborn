//! Film scripts use the current game stream registry. The scrolling credits
//! borrow the normal HUD overlay and suspend a recording at its program cursor.
#![forbid(unsafe_code)]

use super::SessionCutsceneHost;
use crate::game_housekeeping::{GameInitLists, GameInlineState};
use crate::load_save_ui::{
    parse_credits_with_lookup, CreditEntry, CREDIT_ENTRY_BYTES, MAX_CREDITS_BYTES,
};
use crate::native_precision::{add, mul};
use crate::original_program::{RuntimeView, ScriptFilmCommand};
use crate::session_hud_overlay::{load_localized_text_db, CreditsOverlay, CreditsOverlayLine};
use lhr_assets::Installation;

impl SessionCutsceneHost {
    pub(crate) fn execute_film(
        &mut self,
        command: ScriptFilmCommand,
        fields: RuntimeView<'_>,
        game: &mut GameInlineState,
        lists: &mut GameInitLists,
        installation: &Installation,
    ) -> Result<(), String> {
        // mafia-re 2a0d9f5 game/mission/game.cpp:3919-3946. These are the
        // live IShow IDs. No additional stream or music player is created.
        let music = &mut lists.film_music_streams;
        match command {
            ScriptFilmCommand::SetMusic(handle) => {
                if !music.contains(&handle) {
                    music.push(handle);
                }
            }
            ScriptFilmCommand::GetMusic { register, index } => {
                let handle = usize::try_from(index)
                    .ok()
                    .and_then(|i| music.get(i))
                    .copied()
                    .unwrap_or(-1);
                let slot = fields
                    .floats
                    .as_deref_mut()
                    .and_then(|bank| bank.get_mut(register))
                    .ok_or("GETFILMMUSIC float register unavailable")?;
                *slot = handle as f32;
                crate::native_precision::record_precision(f64::from(*slot) != f64::from(handle));
            }
            ScriptFilmCommand::SetPosition {
                handle,
                position_ms,
            } => {
                // mafia-re 2a0d9f5 ls3df/IGraph/IShow.cpp:923-948.
                if let Some(show) = game
                    .stream_shows
                    .shows
                    .iter_mut()
                    .rev()
                    .find(|show| show.id == handle)
                {
                    show.seek_ms(position_ms);
                }
            }
            ScriptFilmCommand::GetPosition { handle, register } => {
                // mafia-re 2a0d9f5 ls3df/IGraph/IShow.cpp:955-972.
                if let Some(show) = game.stream_shows.find(handle) {
                    let slot = fields
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(register))
                        .ok_or("STREAM_GETPOS float register unavailable")?;
                    *slot = show.position_ms as f32;
                    crate::native_precision::record_precision(
                        f64::from(*slot) != f64::from(show.position_ms),
                    );
                }
            }
            ScriptFilmCommand::Credits => {
                let result = if self.credits.is_some() {
                    Err("SUBTITLE: credits already running".into())
                } else {
                    load_credits(installation)
                };
                let credits = result.map_err(|error| {
                    let source = fields.command_location(None);
                    self.interrupt_recording(format!("{source}: {error}"))
                })?;
                self.credits = Some(credits);
            }
        }
        Ok(())
    }

    /// The HUD only needs lines close to the visible 600-unit design area.
    pub fn credits_overlay(&self) -> Option<CreditsOverlay> {
        let credits = self.credits.as_ref()?;
        let first = credits
            .lines
            .partition_point(|line| line.y < credits.scroll_y - 100.0);
        let end = credits
            .lines
            .partition_point(|line| line.y <= credits.scroll_y + 600.0);
        Some(CreditsOverlay {
            lines: credits.lines[first..end].to_vec(),
            header: credits.header.clone(),
            footer_hint: credits.footer_hint.clone(),
            scroll_y: credits.scroll_y,
            total_height: credits.total_height,
        })
    }

    /// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3861-3905. ExecuteCredits
    /// runs its own frame loop. Preserve that clock across host frames
    /// without advancing the underlying recording while the credits scroll.
    pub(crate) fn tick_credits(&mut self, dt_ms: u32) -> bool {
        let Some(credits) = &mut self.credits else {
            return false;
        };
        credits.scroll_y = add(credits.scroll_y, mul(dt_ms.min(200) as f32, 0.03));
        if credits.scroll_y > credits.total_height {
            self.credits = None;
            false
        } else {
            true
        }
    }
}

fn load_credits(installation: &Installation) -> Result<CreditsOverlay, String> {
    let source = "tables/credits.def";
    let raw = installation
        .read_optional_original_path(source)
        .map_err(|error| format!("SUBTITLE: open {source}: {error}"))?
        .ok_or_else(|| format!("SUBTITLE: missing {source}"))?;
    let (rows, remainder) = raw.as_chunks::<CREDIT_ENTRY_BYTES>();
    if rows.is_empty() || raw.len() > MAX_CREDITS_BYTES || !remainder.is_empty() {
        return Err(format!("SUBTITLE: invalid {source} length {}", raw.len()));
    }
    let mut entries = rows
        .iter()
        .map(|row| CreditEntry::from_bytes(row))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| format!("SUBTITLE: invalid entry in {source}"))?;
    let db = load_localized_text_db(installation);
    // A present, empty title still takes up its authored vertical space.
    // The subtitle HUD lookup intentionally discards blank strings.
    parse_credits_with_lookup(&mut entries, |id| db.as_ref()?.get(id).map(str::to_owned));
    if let Some(entry) = entries
        .iter()
        .find(|entry| entry.title_id != 0 && entry.title.is_none())
    {
        return Err(format!(
            "SUBTITLE: missing localized credit title {}",
            entry.title_id
        ));
    }
    let total_height = entries.last().expect("non-empty credits").y + 100.0;
    let lines = entries
        .into_iter()
        .map(|entry| CreditsOverlayLine {
            credit_type: entry.credit_type,
            y: entry.y,
            title: entry.title.unwrap_or_default(),
            text: entry.text,
            text2: entry.text2,
        })
        .collect();
    Ok(CreditsOverlay {
        header: String::new(),
        footer_hint: String::new(),
        lines,
        scroll_y: 0.0,
        total_height,
    })
}
