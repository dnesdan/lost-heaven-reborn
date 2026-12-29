//! Built-in 5x7 ASCII bitmap font with Czech/Latin-1 diacritic folding and text measurement/wrapping helpers.
#![forbid(unsafe_code)]

use crate::mafia_hud_assets::{MafiaBitmapFont, MafiaHudAssets};
pub(super) fn hud_font(assets: Option<&MafiaHudAssets>) -> Option<&MafiaBitmapFont> {
    assets.and_then(|a| a.font_hud.as_ref().or(a.font_menu.as_ref()))
}

pub(super) fn menu_font(assets: Option<&MafiaHudAssets>) -> Option<&MafiaBitmapFont> {
    assets.and_then(|a| a.font_menu.as_ref().or(a.font_hud.as_ref()))
}

pub(super) fn title_font(assets: Option<&MafiaHudAssets>) -> Option<&MafiaBitmapFont> {
    assets.and_then(|a| {
        a.font_title
            .as_ref()
            .or(a.font_menu.as_ref())
            .or(a.font_hud.as_ref())
    })
}

pub(super) fn measure_hud_text(
    text: &str,
    font: Option<&MafiaBitmapFont>,
    line_height_px: f32,
    fallback_scale: i32,
) -> f32 {
    if let Some(f) = font {
        f.measure_width_px(text, line_height_px)
    } else {
        text_width_px(text, fallback_scale) as f32
    }
}

pub(super) fn text_width_px(text: &str, pixel_scale: i32) -> i32 {
    let count = text.chars().count() as i32;
    if count <= 0 {
        return 0;
    }
    let s = pixel_scale.max(1);
    count * 6 * s - s
}

pub(super) fn clean_hud_localized_text(raw: &str) -> String {
    let normalized = if raw.contains('~') {
        std::borrow::Cow::Owned(raw.replace("~~", "\n").replace('~', " "))
    } else {
        std::borrow::Cow::Borrowed(raw)
    };
    let mut out = String::with_capacity(normalized.len());
    let mut pending_space = false;
    for ch in normalized.chars() {
        if ch == '\n' || ch == '\r' || ch == '$' {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            pending_space = false;
        } else if ch.is_whitespace() {
            if !out.is_empty() && !out.ends_with('\n') {
                pending_space = true;
            }
        } else if !ch.is_control() {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    out.trim().to_string()
}

pub(super) fn truncate_with_ellipsis(line: &str, max_chars: usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= max_chars {
        return line.to_string();
    }
    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }
    let keep = max_chars - 3;
    let mut s: String = chars[..keep].iter().collect();
    while s.ends_with(' ') {
        s.pop();
    }
    s.push_str("...");
    s
}

fn force_append_ellipsis(line: &str, max_chars: usize) -> String {
    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }
    let chars: Vec<char> = line.chars().collect();
    let keep = chars.len().min(max_chars - 3);
    let mut s: String = chars[..keep].iter().collect();
    while s.ends_with(' ') {
        s.pop();
    }
    s.push_str("...");
    s
}

/// Word-wrap `text` into at most `max_lines` lines of at most `max_chars`
/// characters each, honoring explicit newlines and adding `"..."` on overflow.
pub(super) fn wrap_hud_lines(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    if max_chars == 0 || max_lines == 0 {
        return Vec::new();
    }
    let cleaned = clean_hud_localized_text(text);
    if cleaned.is_empty() {
        return Vec::new();
    }

    let mut lines: Vec<String> = Vec::new();
    let mut overflowed = false;

    'paragraphs: for paragraph in cleaned.split('\n') {
        let trimmed = paragraph.trim();
        if trimmed.is_empty() {
            continue;
        }
        if lines.len() >= max_lines {
            overflowed = true;
            break 'paragraphs;
        }
        let mut current = String::new();
        for word in trimmed.split_whitespace() {
            let word_len = word.chars().count();
            let cur_len = current.chars().count();
            if cur_len == 0 {
                if word_len <= max_chars {
                    current.push_str(word);
                } else {
                    let mut chars = word.chars();
                    while !chars.as_str().is_empty() {
                        if lines.len() + 1 >= max_lines {
                            overflowed = chars.as_str().chars().count() > max_chars;
                            lines.push(truncate_with_ellipsis(chars.as_str(), max_chars));
                            break 'paragraphs;
                        }
                        let chunk: String = chars.by_ref().take(max_chars).collect();
                        lines.push(chunk);
                    }
                }
            } else if cur_len + 1 + word_len <= max_chars {
                current.push(' ');
                current.push_str(word);
            } else if lines.len() + 1 >= max_lines {
                let mut combined = current;
                combined.push(' ');
                combined.push_str(word);
                lines.push(truncate_with_ellipsis(&combined, max_chars));
                overflowed = true;
                break 'paragraphs;
            } else {
                lines.push(current);
                if word_len <= max_chars {
                    current = word.to_string();
                } else {
                    let mut chars = word.chars();
                    let first: String = chars.by_ref().take(max_chars).collect();
                    if !chars.as_str().is_empty() {
                        if lines.len() + 1 >= max_lines {
                            lines.push(truncate_with_ellipsis(word, max_chars));
                            overflowed = true;
                            break 'paragraphs;
                        }
                        lines.push(first);
                        current = truncate_with_ellipsis(chars.as_str(), max_chars);
                    } else {
                        current = first;
                    }
                }
            }
        }
        if !current.is_empty() {
            if lines.len() >= max_lines {
                overflowed = true;
                break 'paragraphs;
            }
            lines.push(current);
        }
    }

    if overflowed && lines.len() == max_lines {
        if let Some(last) = lines.last_mut() {
            if !last.ends_with("...") {
                *last = force_append_ellipsis(last, max_chars);
            }
        }
    }
    lines
}

pub(super) fn truncate_hud_text(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let mut out: String = text.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

/// Fold Latin-1, Czech, Slovak, Polish, and Central/Western European accented
/// characters and typographic punctuation into uppercase ASCII for the built-in
/// 5x7 bitmap HUD font (e.g., `á->A`, `č->C`, `ď->D`, `é/ě->E`, `í->I`, `ň->N`,
/// `ó->O`, `ř->R`, `š->S`, `ť->T`, `ú/ů->U`, `ý->Y`, `ž->Z`).
pub fn fold_hud_char(ch: char) -> char {
    match ch {
        'a' | 'A' | 'á' | 'Á' | 'à' | 'À' | 'â' | 'Â' | 'ä' | 'Ä' | 'ã' | 'Ã' | 'å' | 'Å' | 'ă'
        | 'Ă' | 'ą' | 'Ą' | 'ā' | 'Ā' => 'A',
        'c' | 'C' | 'č' | 'Č' | 'ć' | 'Ć' | 'ç' | 'Ç' | 'ĉ' | 'Ĉ' => 'C',
        'd' | 'D' | 'ď' | 'Ď' | 'đ' | 'Đ' => 'D',
        'e' | 'E' | 'é' | 'É' | 'ě' | 'Ě' | 'è' | 'È' | 'ê' | 'Ê' | 'ë' | 'Ë' | 'ę' | 'Ę' | 'ē'
        | 'Ē' => 'E',
        'g' | 'G' | 'ğ' | 'Ğ' | 'ĝ' | 'Ĝ' => 'G',
        'i' | 'I' | 'í' | 'Í' | 'ì' | 'Ì' | 'î' | 'Î' | 'ï' | 'Ï' | 'ī' | 'Ī' | 'į' | 'Į' => {
            'I'
        }
        'l' | 'L' | 'ł' | 'Ł' | 'ľ' | 'Ľ' | 'ĺ' | 'Ĺ' => 'L',
        'n' | 'N' | 'ň' | 'Ň' | 'ń' | 'Ń' | 'ñ' | 'Ñ' => 'N',
        'o' | 'O' | 'ó' | 'Ó' | 'ò' | 'Ò' | 'ô' | 'Ô' | 'ö' | 'Ö' | 'õ' | 'Õ' | 'ő' | 'Ő' | 'ø'
        | 'Ø' => 'O',
        'r' | 'R' | 'ř' | 'Ř' | 'ŕ' | 'Ŕ' => 'R',
        's' | 'S' | 'š' | 'Š' | 'ś' | 'Ś' | 'ş' | 'Ş' | 'ș' | 'Ș' | 'ß' => 'S',
        't' | 'T' | 'ť' | 'Ť' | 'ţ' | 'Ţ' | 'ț' | 'Ț' => 'T',
        'u' | 'U' | 'ú' | 'Ú' | 'ů' | 'Ů' | 'ù' | 'Ù' | 'û' | 'Û' | 'ü' | 'Ü' | 'ű' | 'Ű' | 'ū'
        | 'Ū' => 'U',
        'y' | 'Y' | 'ý' | 'Ý' | 'ÿ' | 'Ÿ' => 'Y',
        'z' | 'Z' | 'ž' | 'Ž' | 'ź' | 'Ź' | 'ż' | 'Ż' => 'Z',
        '–' | '—' | '−' => '-',
        '→' => '>',
        '’' | '‘' | '`' => '\'',
        '„' | '“' | '”' => '"',
        other => other.to_ascii_uppercase(),
    }
}

pub(super) fn glyph_5x7(ch: char) -> [u8; 7] {
    match fold_hud_char(ch) {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        ':' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        '%' => [
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        '?' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100,
        ],
        '\'' => [
            0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        '"' => [
            0b01010, 0b01010, 0b01010, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        ';' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '>' => [
            0b10000, 0b01000, 0b00100, 0b00010, 0b00100, 0b01000, 0b10000,
        ],
        '<' => [
            0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010,
        ],
        '[' => [
            0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110,
        ],
        ']' => [
            0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110,
        ],
        '$' => [
            0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100,
        ],
        _ => [0; 7],
    }
}
