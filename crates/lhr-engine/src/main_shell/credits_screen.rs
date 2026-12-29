//! Auto-scrolling 1930s Mafia Credits screen parsed from `tables/credits.def`.

use crate::DiskLoadSaveHost;
use winit::keyboard::KeyCode;

/// Live auto-scrolling 1930s Credits state parsed from `tables/credits.def` via
/// [`lhr_engine::load_save_ui::parse_credits`].
#[derive(Clone, Debug)]
pub(crate) struct CreditsScreenState {
    pub(crate) lines: Vec<lhr_engine::session_hud_overlay::CreditsOverlayLine>,
    pub(crate) scroll_y: f32,
    pub(crate) total_height: f32,
    pub(crate) last_tick: Option<std::time::Instant>,
}

impl CreditsScreenState {
    pub(crate) fn from_raw_bytes(raw: &[u8], text_db: Option<&lhr_assets::TextDb>) -> Self {
        use lhr_engine::load_save_ui::{parse_credits, CreditEntry, CREDIT_ENTRY_BYTES};
        let count = raw.len() / CREDIT_ENTRY_BYTES;
        let mut parsed = Vec::with_capacity(count);
        for i in 0..count {
            let off = i * CREDIT_ENTRY_BYTES;
            if let Some(entry) = CreditEntry::from_bytes(&raw[off..off + CREDIT_ENTRY_BYTES]) {
                parsed.push(entry);
            }
        }
        let host = DiskLoadSaveHost {
            base_dir: std::path::Path::new("."),
            text_db,
        };
        parse_credits(&mut parsed, &host);

        let lines: Vec<lhr_engine::session_hud_overlay::CreditsOverlayLine> = parsed
            .into_iter()
            .map(
                |entry| lhr_engine::session_hud_overlay::CreditsOverlayLine {
                    credit_type: entry.credit_type,
                    y: entry.y,
                    title: entry.title.unwrap_or_default(),
                    text: entry.text,
                    text2: entry.text2,
                },
            )
            .collect();

        if lines.is_empty() {
            return Self::fallback();
        }
        let total_height = lines
            .last()
            .map(|l| l.y + 120.0)
            .filter(|v| v.is_finite())
            .unwrap_or(720.0);
        Self {
            lines,
            scroll_y: 480.0,
            total_height,
            last_tick: Some(std::time::Instant::now()),
        }
    }

    pub(crate) fn fallback() -> Self {
        use lhr_engine::load_save_ui::{CREDIT_HEADING, CREDIT_TITLE_BESIDE};
        let lines = vec![
            lhr_engine::session_hud_overlay::CreditsOverlayLine {
                credit_type: CREDIT_HEADING,
                y: 600.0,
                title: "MAFIA — THE CITY OF LOST HEAVEN".to_string(),
                text: String::new(),
                text2: String::new(),
            },
            lhr_engine::session_hud_overlay::CreditsOverlayLine {
                credit_type: CREDIT_TITLE_BESIDE,
                y: 670.0,
                title: "ILLUSION SOFTWORKS".to_string(),
                text: "Lost Heaven Reborn".to_string(),
                text2: String::new(),
            },
        ];
        Self {
            lines,
            scroll_y: 480.0,
            total_height: 820.0,
            last_tick: Some(std::time::Instant::now()),
        }
    }

    pub(crate) fn load_from_installation(installation: Option<&lhr_assets::Installation>) -> Self {
        let Some(installation) = installation else {
            return Self::fallback();
        };
        let text_db = lhr_engine::session_hud_overlay::load_localized_text_db(installation);
        match installation.read_optional("tables/credits.def") {
            Ok(Some(bytes)) if !bytes.is_empty() => Self::from_raw_bytes(&bytes, text_db.as_ref()),
            _ => Self::fallback(),
        }
    }

    pub(crate) fn advance(&mut self, dt_s: f32) {
        if !dt_s.is_finite() || dt_s <= 0.0 {
            return;
        }
        self.scroll_y += dt_s.min(0.25) * 42.0;
        if self.scroll_y > self.total_height {
            self.scroll_y = 0.0;
        }
    }

    pub(crate) fn scroll_manual(&mut self, delta: f32) {
        if !delta.is_finite() {
            return;
        }
        self.scroll_y = (self.scroll_y + delta).clamp(0.0, self.total_height.max(600.0));
    }

    pub(crate) fn to_overlay(&self) -> lhr_engine::session_hud_overlay::CreditsOverlay {
        lhr_engine::session_hud_overlay::CreditsOverlay {
            header: "AUTOŘI — MAFIA".to_string(),
            lines: self.lines.clone(),
            scroll_y: self.scroll_y,
            total_height: self.total_height,
            footer_hint: "[Šipky] Posun   [Esc / Enter] Zpět".to_string(),
        }
    }
}

/// Outcome of feeding a key into the Credits screen (`MenuShellPhase::Credits`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CreditsKeyOutcome {
    Stay,
    CloseToMainMenu,
}

pub(crate) fn handle_credits_key(
    credits: &mut CreditsScreenState,
    code: KeyCode,
) -> CreditsKeyOutcome {
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            credits.scroll_manual(-48.0);
            CreditsKeyOutcome::Stay
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            credits.scroll_manual(48.0);
            CreditsKeyOutcome::Stay
        }
        KeyCode::PageUp => {
            credits.scroll_manual(-160.0);
            CreditsKeyOutcome::Stay
        }
        KeyCode::PageDown => {
            credits.scroll_manual(160.0);
            CreditsKeyOutcome::Stay
        }
        KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
            CreditsKeyOutcome::CloseToMainMenu
        }
        _ => CreditsKeyOutcome::Stay,
    }
}
