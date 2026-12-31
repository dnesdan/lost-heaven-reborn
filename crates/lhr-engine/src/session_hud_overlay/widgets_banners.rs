//! Cutscene letterbox/fade, subtitles, objective card, status toasts, mission/chapter/game-over banners, and prompts.
#![forbid(unsafe_code)]

use super::bitmap_font::{
    clean_hud_localized_text, hud_font, measure_hud_text, text_width_px, title_font,
    truncate_with_ellipsis, wrap_hud_lines,
};
use super::objectives;
use super::race;
use super::software_widgets::{
    hud_bitmap_text_scale, lerp_u8, sanitize_unit, Canvas, HudLayout, COL_BRASS_HIGHLIGHT,
    COL_BRASS_OUTER, COL_BRASS_SHADOW, COL_CHAPTER_BANNER_BG, COL_CHAPTER_BANNER_INNER,
    COL_IVORY_BRIGHT, COL_MISSION_BANNER_BG, COL_MISSION_BANNER_INNER, COL_PANEL_BG,
    COL_PANEL_RECESS, COL_POLICE_NAVY_WANTED_BG, COL_PROMPT_PILL_BG, COL_RADAR_TRAM_STEEL_BLUE,
    COL_SUBTITLE_BG, COL_TOAST_MAHOGANY,
};
use super::telemetry::LiveHudTelemetry;
use super::widgets_combat::{mafia_scale_800, police_alert_geometry, police_alert_retail_bottom};
use crate::mafia_hud_assets::{MafiaBitmapFont, MafiaHudAssets};
#[derive(Clone, Debug)]
pub(super) struct SubtitleBarGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) pad_y: f32,
    pub(super) text_scale: i32,
    pub(super) line_step: i32,
    pub(super) lines: Vec<String>,
}

#[derive(Clone, Debug)]
pub(super) struct ObjectiveCardGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) pad_x: f32,
    pub(super) header_h: f32,
    pub(super) line_step: f32,
    pub(super) lines: Vec<String>,
    pub(super) label: String,
    pub(super) map_keys: &'static str,
    pub(super) sc: f32,
}

pub(super) fn subtitle_bar_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<SubtitleBarGeometry> {
    let raw = telemetry.subtitle_text.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let max_bar_w = (w * 0.52)
        .min(620.0 * sc)
        .max(24.0)
        .min((w - 2.0 * margin).max(12.0));
    let pad_x = (14.0 * sc).max(3.0);
    let pad_y = (8.0 * sc).max(2.0);
    let text_scale = if sc >= 0.85 {
        hud_bitmap_text_scale(width, sc)
    } else {
        1
    };
    let char_adv = (6 * text_scale) as f32;
    let inner_w = (max_bar_w - 2.0 * pad_x).max(char_adv);
    let max_chars = ((inner_w / char_adv).floor() as usize).max(6);
    let lines = wrap_hud_lines(&cleaned, max_chars, 2);
    if lines.is_empty() {
        return None;
    }

    let max_line_px = lines
        .iter()
        .map(|line| text_width_px(line, text_scale) as f32)
        .fold(0.0_f32, f32::max);
    let bar_w = if sc >= 0.55 {
        (max_line_px + 2.0 * pad_x)
            .max((140.0 * sc).min(max_bar_w))
            .min(max_bar_w)
    } else {
        max_bar_w
    };
    let line_h = (7 * text_scale) as f32;
    let line_gap = (4.0 * sc).max(2.0);
    let line_step = (line_h + line_gap).round() as i32;
    let text_block_h = if sc >= 0.55 {
        line_h * (lines.len() as f32) + line_gap * ((lines.len().saturating_sub(1)) as f32)
    } else {
        (8.0 * sc).max(4.0)
    };
    let bar_h = (text_block_h + 2.0 * pad_y).min((h * 0.25).max(8.0));
    let x = ((w - bar_w) * 0.5).clamp(0.0, (w - bar_w).max(0.0));
    let y = (h - margin - bar_h).max(0.0);

    Some(SubtitleBarGeometry {
        x,
        y,
        w: bar_w,
        h: bar_h,
        pad_y,
        text_scale,
        line_step,
        lines,
    })
}

fn blit_cutscene_overlay_texture(
    canvas: &mut Canvas<'_>,
    tex: &lhr_assets::Texture,
    alpha_scale: f32,
    force_opaque: bool,
) {
    if canvas.width <= 0 || canvas.height <= 0 || tex.width == 0 || tex.height == 0 {
        return;
    }
    let Some(required) = (tex.width as usize)
        .checked_mul(tex.height as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    if tex.rgba.len() < required {
        return;
    }
    let scale = if force_opaque {
        1.0
    } else {
        sanitize_unit(alpha_scale)
    };
    if scale <= 0.004 {
        return;
    }

    let dw = canvas.width;
    let dh = canvas.height;
    let sw = tex.width as usize;
    let sh = tex.height as usize;
    let inv_dw = 1.0 / (dw as f32);
    let inv_dh = 1.0 / (dh as f32);
    let max_sx = (sw - 1) as f32;
    let max_sy = (sh - 1) as f32;

    for py in 0..dh {
        let v = ((py as f32 + 0.5) * inv_dh * (sh as f32) - 0.5).clamp(0.0, max_sy);
        let y0 = (v.floor() as usize).min(sh - 1);
        let y1 = (y0 + 1).min(sh - 1);
        let fy = v - (y0 as f32);
        let row0 = y0 * sw;
        let row1 = y1 * sw;
        for px in 0..dw {
            let u = ((px as f32 + 0.5) * inv_dw * (sw as f32) - 0.5).clamp(0.0, max_sx);
            let x0 = (u.floor() as usize).min(sw - 1);
            let x1 = (x0 + 1).min(sw - 1);
            let fx = u - (x0 as f32);

            let i00 = (row0 + x0) * 4;
            let i10 = (row0 + x1) * 4;
            let i01 = (row1 + x0) * 4;
            let i11 = (row1 + x1) * 4;
            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let sample = |ch: usize| -> u8 {
                let val = f32::from(tex.rgba[i00 + ch]) * w00
                    + f32::from(tex.rgba[i10 + ch]) * w10
                    + f32::from(tex.rgba[i01 + ch]) * w01
                    + f32::from(tex.rgba[i11 + ch]) * w11;
                val.round().clamp(0.0, 255.0) as u8
            };
            let r = sample(0);
            let g = sample(1);
            let b = sample(2);
            let a = if force_opaque { 255 } else { sample(3) };
            canvas.blend_pixel(px, py, [r, g, b, a], scale);
        }
    }
}

pub(super) fn draw_cutscene_fade_overlay(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    let alpha = sanitize_unit(telemetry.cutscene_fade_alpha);
    let draw_solid_fade = |canvas: &mut Canvas<'_>, alpha: f32| {
        if alpha <= 0.004 {
            return;
        }
        let color = telemetry.cutscene_fade_color;
        let r = ((color >> 16) & 0xff) as u8;
        let g = ((color >> 8) & 0xff) as u8;
        let b = (color & 0xff) as u8;
        let a = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        if a == 0 {
            return;
        }
        canvas.fill_rect(
            0.0,
            0.0,
            canvas.width as f32,
            canvas.height as f32,
            [r, g, b, a],
        );
    };

    if let Some(tex) = telemetry.cutscene_overlay_texture.as_deref() {
        // mafia-re game/ui/g_indicators.cpp:1895-1988 (`DrawAll`):
        // opaque mode blits the fullscreen overlay texture at 100% opacity beneath
        // any fade tint; translucent mode modulates the overlay texture by fade alpha.
        if telemetry.cutscene_overlay_opaque {
            blit_cutscene_overlay_texture(canvas, tex, 1.0, true);
            draw_solid_fade(canvas, alpha);
        } else {
            blit_cutscene_overlay_texture(canvas, tex, alpha, false);
        }
        return;
    }

    draw_solid_fade(canvas, alpha);
}

pub(super) fn draw_cutscene_letterbox(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let bar_h = ((h * 0.11).round().max(1.0)).min((h * 0.5).floor().max(1.0));
    let bottom_y = (h - bar_h).max(0.0);

    // Authentic 1930s widescreen cinema black letterbox bars (top and bottom).
    let black = [0, 0, 0, 255];
    canvas.fill_rect(0.0, 0.0, w, bar_h, black);
    canvas.fill_rect(0.0, bottom_y, w, bar_h, black);

    // Subtle 1 px dark-brass inner hairline along each bar's cinema-frame edge.
    if bar_h >= 2.0 && h >= 4.0 {
        let hairline = [92, 68, 32, 200];
        canvas.fill_rect(0.0, bar_h - 1.0, w, 1.0, hairline);
        canvas.fill_rect(0.0, bottom_y, w, 1.0, hairline);
    }

    // Render active subtitle cleanly centered inside the bottom letterbox bar.
    let Some(raw) = telemetry.subtitle_text.as_deref() else {
        return;
    };
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() {
        return;
    }

    let sc = layout.scale;
    if sc < 0.45 {
        return;
    }

    let sub_col = [245, 240, 224, 255];
    if let Some(font) = hud_font(assets) {
        let mut line_h = (20.0 * sc).clamp(11.0, 72.0);
        let line_gap = (4.0 * sc).max(2.0);
        let max_chars = ((w * 0.78) / (line_h * 0.55).max(4.0)).floor() as usize;
        let lines = wrap_hud_lines(&cleaned, max_chars.max(8), 2);
        if lines.is_empty() {
            return;
        }
        let max_block_h = (bar_h - 6.0).max(10.0);
        let mut total_h =
            line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
        if total_h > max_block_h {
            line_h = ((max_block_h - line_gap * (lines.len().saturating_sub(1) as f32))
                / (lines.len() as f32))
                .max(9.0);
            total_h =
                line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
        }
        let start_y = bottom_y + ((bar_h - total_h) * 0.5).max(2.0);
        for (idx, line) in lines.iter().enumerate() {
            let lw = font.measure_width_px(line, line_h);
            let tx = ((w - lw) * 0.5).max(4.0);
            let ty = start_y + (idx as f32) * (line_h + line_gap);
            font.draw_text_rgba8(
                canvas.rgba,
                canvas.width as u32,
                canvas.height as u32,
                tx,
                ty,
                line_h,
                sub_col,
                true,
                line,
            );
        }
        return;
    }

    let mut text_scale = if sc >= 0.85 {
        hud_bitmap_text_scale(canvas.width as u32, sc)
    } else {
        1
    };
    let line_gap = (4.0 * sc).max(2.0);
    let max_chars = (((w * 0.80) / ((6 * text_scale) as f32)).floor() as usize).max(8);
    let mut lines = wrap_hud_lines(&cleaned, max_chars, 2);
    if lines.is_empty() {
        return;
    }
    let mut line_h = (7 * text_scale) as f32;
    let mut total_h =
        line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
    if text_scale > 1 && total_h > (bar_h - 4.0) {
        text_scale = 1;
        let max_chars_1x = (((w * 0.80) / 6.0).floor() as usize).max(8);
        lines = wrap_hud_lines(&cleaned, max_chars_1x, 2);
        line_h = 7.0;
        total_h = line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
    }
    let line_step = (line_h + line_gap).round() as i32;
    let start_y = (bottom_y + ((bar_h - total_h) * 0.5).max(2.0)).round() as i32;
    for (idx, line) in lines.iter().enumerate() {
        let lw = text_width_px(line, text_scale) as f32;
        let tx = ((w - lw) * 0.5).round() as i32;
        let ty = start_y + (idx as i32) * line_step;
        canvas.draw_text(tx, ty, line, text_scale, COL_IVORY_BRIGHT, true);
    }
}

pub(super) fn draw_subtitle_bar(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        subtitle_bar_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;

    // Authentic Mafia 1 movie-style subtitles when Czech MafiaBitmapFont is loaded:
    // warm cream-white text with crisp drop shadow, NO bulky dark box.
    if let Some(font) = hud_font(assets) {
        if sc < 0.45 {
            return;
        }
        let w = canvas.width as f32;
        let h = canvas.height as f32;
        let line_h = (20.0 * sc).clamp(11.0, 72.0);
        let line_gap = (4.0 * sc).max(2.0);
        let total_h = line_h * (geom.lines.len() as f32)
            + line_gap * (geom.lines.len().saturating_sub(1) as f32);
        let margin_bottom = (20.0 * sc).max(4.0);
        let start_y = (h - margin_bottom - total_h).max(0.0);
        let sub_col = [245, 240, 224, 255];

        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = font.measure_width_px(line, line_h);
            let tx = ((w - lw) * 0.5).max(4.0);
            let ty = start_y + (idx as f32) * (line_h + line_gap);
            font.draw_text_rgba8(
                canvas.rgba,
                canvas.width as u32,
                canvas.height as u32,
                tx,
                ty,
                line_h,
                sub_col,
                true,
                line,
            );
        }
        return;
    }

    // Soft drop shadow + translucent dark parchment/charcoal backing.
    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 120],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_SUBTITLE_BG);

    // Gold hairline frame + subtle inner brass accent.
    let outer_t = (1.5 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_OUTER);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.6),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.55 {
        let start_y = (geom.y + geom.pad_y).round() as i32;
        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = text_width_px(line, geom.text_scale) as f32;
            let tx = (geom.x + (geom.w - lw) * 0.5).round() as i32;
            let ty = start_y + (idx as i32) * geom.line_step;
            canvas.draw_text(tx, ty, line, geom.text_scale, COL_IVORY_BRIGHT, true);
        }
    }
}

pub(super) fn objective_card_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    font: Option<&MafiaBitmapFont>,
) -> Option<ObjectiveCardGeometry> {
    objectives::card_geometry(width, height, layout, telemetry, font)
}

/// Borderless Mafia 1 console-style objective text layout rendered above the
/// bottom-left health/ammo panel when retail Mafia fonts are loaded (`g_indicators.cpp:2862`).
#[derive(Clone, Debug)]
pub(super) struct RetailObjectiveLayout {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) line_h: f32,
    pub(super) line_step: f32,
    pub(super) lines: Vec<String>,
}

pub(super) const COL_RETAIL_OBJECTIVE_IVORY: [u8; 4] = [248, 240, 212, 245];

pub(super) fn retail_objective_layout(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    font: &MafiaBitmapFont,
) -> Option<RetailObjectiveLayout> {
    if telemetry.championship_hud.is_some()
        || telemetry.full_map_open
        || width == 0
        || height == 0
        || layout.scale < 0.45
    {
        return None;
    }
    let raw = telemetry.objective_text.as_deref()?;
    let mut active = raw
        .split("\n\n")
        .map(clean_hud_localized_text)
        .find(|s| !s.is_empty())?
        .replace('\n', " ");
    if let Some(dist) = telemetry
        .objective_distance_m
        .filter(|d| d.is_finite() && *d >= 0.0)
    {
        active.push_str(&format!(" ({} m)", dist.round() as u32));
    }

    let w = width as f32;
    let h = height as f32;
    let scale_800 = mafia_scale_800(w, h);
    let line_h = (15.0 * scale_800).clamp(9.0, 48.0);
    let line_step = (16.5 * scale_800).max(line_h + 1.5);
    let max_w = (w * 0.46).max(40.0);

    // Word-wrap up to 2 lines using actual retail font glyph widths.
    let mut lines: Vec<String> = Vec::with_capacity(2);
    let mut current = String::new();
    let mut overflowed = false;
    for word in active.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if font.measure_width_px(&candidate, line_h) <= max_w {
            current = candidate;
        } else if lines.is_empty() {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
            } else {
                current = candidate;
                lines.push(std::mem::take(&mut current));
            }
        } else {
            overflowed = true;
            break;
        }
    }
    if !current.is_empty() {
        if lines.len() < 2 {
            lines.push(current);
        } else {
            overflowed = true;
        }
    }
    if lines.is_empty() {
        return None;
    }
    if overflowed
        || lines
            .iter()
            .any(|l| font.measure_width_px(l, line_h) > max_w)
    {
        if let Some(last) = lines.last_mut() {
            while !last.is_empty()
                && (last.ends_with(' ')
                    || font.measure_width_px(&format!("{last}..."), line_h) > max_w)
            {
                last.pop();
            }
            if font.measure_width_px("...", line_h) <= max_w {
                last.push_str("...");
            }
        }
    }

    let line_block_h = line_h + line_step * (lines.len().saturating_sub(1) as f32);
    let has_drawn_weapon_label = !telemetry.weapon_holstered
        && (telemetry
            .weapon_label
            .as_deref()
            .is_some_and(|s| !clean_hud_localized_text(s).is_empty())
            || telemetry.reloading);
    let bottom_panel_top = h - if has_drawn_weapon_label { 56.0 } else { 40.0 } * scale_800;
    let x = layout.safe_x + 9.0 * scale_800;
    let min_y = layout.radar_cy + layout.radar_outer_r + 8.0 * scale_800;
    let y = (bottom_panel_top - line_block_h)
        .max(min_y)
        .clamp(0.0, (h - line_block_h).max(0.0));

    Some(RetailObjectiveLayout {
        x,
        y,
        line_h,
        line_step,
        lines,
    })
}

pub(super) fn draw_objective_card(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    // When retail Mafia fonts are loaded, omit the non-original top-right RPG "ÚKOL" box
    // and render the active objective as borderless Mafia 1 console text above the bottom-left
    // health/ammo panel (`g_indicators.cpp:2862`).
    if let Some(font) = hud_font(assets) {
        let Some(retail) = retail_objective_layout(
            canvas.width as u32,
            canvas.height as u32,
            layout,
            telemetry,
            font,
        ) else {
            return;
        };
        for (idx, line) in retail.lines.iter().enumerate() {
            let ly = retail.y + (idx as f32) * retail.line_step;
            font.draw_text_rgba8(
                canvas.rgba,
                canvas.width as u32,
                canvas.height as u32,
                retail.x,
                ly,
                retail.line_h,
                COL_RETAIL_OBJECTIVE_IVORY,
                true,
                line,
            );
        }
        return;
    }

    let Some(geom) = objective_card_geometry(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        None,
    ) else {
        return;
    };
    let sc = geom.sc;

    // Soft drop shadow + dark translucent card backing.
    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 115],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_PANEL_BG);

    // Gold hairline frame + inner shadow hairline.
    let outer_t = (1.5 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_OUTER);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.6),
            COL_BRASS_SHADOW,
        );
    }

    // Horizontal gold hairline rule below header.
    let rule_y = geom.y + geom.header_h;
    if rule_y + 1.0 < geom.y + geom.h {
        canvas.fill_rect(
            geom.x + geom.pad_x,
            rule_y,
            (geom.w - 2.0 * geom.pad_x).max(1.0),
            (1.0 * sc).max(0.8),
            COL_BRASS_SHADOW,
        );
    }

    objectives::draw_card_text(canvas, &geom, hud_font(assets));
}

/// Compute the lowest occupied Y coordinate among top-center status widgets
/// (police alert badge, police pursuit prompt + arrest bar, and championship
/// racing strip) so banners, toasts, and tram badges stack cleanly underneath
/// without overlapping.
pub(super) fn top_center_status_bottom(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<f32> {
    top_center_status_bottom_with_retail(width, height, layout, telemetry, false)
}

/// Retail-aware variant of [`top_center_status_bottom`]: when `has_retail_police_icons`
/// is `true`, uses the `0textura.tga` icon + `INDF_PROGRESS` bottom and skips the
/// suppressed fallback `police_prompt` pill for `police_tier >= 1`.
pub(super) fn top_center_status_bottom_with_retail(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    has_retail_police_icons: bool,
) -> Option<f32> {
    if width == 0 || height == 0 {
        return None;
    }
    let h = height as f32;
    let sc = layout.scale;
    let gap = (6.0 * sc).max(2.0);
    let badge_bottom = if has_retail_police_icons {
        police_alert_retail_bottom(width, height, telemetry)
    } else {
        police_alert_geometry(width, height, layout, telemetry).map(|g| g.y + g.h)
    };
    let mut bottom = badge_bottom;

    if !telemetry.busted {
        let mut next_y = badge_bottom.map_or((16.0 * sc).max(2.0), |b| b + gap);
        let suppress_police_prompt = has_retail_police_icons && telemetry.police_tier >= 1;
        if !suppress_police_prompt
            && telemetry
                .police_prompt
                .as_deref()
                .map(clean_hud_localized_text)
                .is_some_and(|p| !p.is_empty())
        {
            let line_h = (12.5 * sc).clamp(8.5, 42.0);
            let pad_y = (6.0 * sc).max(2.0);
            let pill_h = (line_h + 2.0 * pad_y).min((h * 0.16).max(6.0)).max(6.0);
            let y = next_y.clamp(0.0, (h - pill_h).max(0.0));
            let pill_bottom = y + pill_h;
            bottom = Some(bottom.map_or(pill_bottom, |b| b.max(pill_bottom)));
            next_y = pill_bottom + gap;
        }
        if sanitize_unit(telemetry.arrest_progress) > 0.01 {
            let box_h = (34.0 * sc).min((h * 0.20).max(8.0)).max(8.0);
            let y = next_y.clamp(0.0, (h - box_h).max(0.0));
            let box_bottom = y + box_h;
            bottom = Some(bottom.map_or(box_bottom, |b| b.max(box_bottom)));
        }
    }

    if telemetry
        .championship_hud
        .as_ref()
        .is_some_and(|c| !c.show_modal)
    {
        return Some(race::strip_bottom(layout));
    }

    bottom
}

/// Centered top status toast pill (dark mahogany + gold trim + warm cream text).
pub(super) fn draw_status_toast(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(raw) = telemetry.status_toast.as_deref() else {
        return;
    };
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || canvas.width <= 0 || canvas.height <= 0 {
        return;
    }

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (14.0 * sc).max(3.0);
    let pill_h = (26.0 * sc).min((h * 0.16).max(6.0)).max(6.0);

    let radar_right = layout.radar_cx + layout.radar_outer_r + (10.0 * sc).max(2.0);
    let mut corridor_w = (w - 2.0 * radar_right).max(w * 0.46);
    if layout.safe_x > 0.0 && telemetry.objective_text.is_some() {
        let obj_sc = race::scale(w, h);
        let obj_w = (310.0 * obj_sc).min(0.32 * w);
        let obj_left = (w - layout.safe_x - 16.0 * obj_sc - obj_w).max(0.0);
        let obj_corridor = ((obj_left - (8.0 * sc).max(2.0)) * 2.0 - w).max(w * 0.24);
        corridor_w = corridor_w.min(obj_corridor);
    }
    let max_w = corridor_w.min((w - 2.0 * margin).max(12.0));

    let font = hud_font(assets);
    let line_h = (12.5 * sc).clamp(9.0, 42.0);
    let max_chars = (((max_w - 2.0 * pad_x).max(6.0)) / 6.0).floor() as usize;
    let first_line = cleaned.lines().next().unwrap_or(&cleaned);
    let display = truncate_with_ellipsis(first_line, max_chars.max(6));
    let text_w = measure_hud_text(&display, font, line_h, 1);

    let pill_w = (text_w + 2.0 * pad_x)
        .max((120.0 * sc).min(max_w))
        .min(max_w)
        .max(8.0);
    let x = ((w - pill_w) * 0.5).clamp(0.0, (w - pill_w).max(0.0));
    let mut y = (78.0 * sc).clamp(0.0, (h - pill_h).max(0.0));
    let has_retail_police_icons = assets.and_then(|a| a.police_icons.as_ref()).is_some();
    if let Some(top_bottom) = top_center_status_bottom_with_retail(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        has_retail_police_icons,
    ) {
        let below_status = top_bottom + (6.0 * sc).max(2.0);
        if below_status > y {
            y = below_status.clamp(0.0, (h - pill_h).max(0.0));
        }
    }
    if let Some(banner) =
        mission_banner_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    {
        let below_banner = banner.y + banner.h + (6.0 * sc).max(2.0);
        if below_banner > y {
            y = below_banner.clamp(0.0, (h - pill_h).max(0.0));
        }
    } else if let Some(chapter) =
        chapter_banner_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    {
        let below_chapter = chapter.y + chapter.h + (6.0 * sc).max(2.0);
        if below_chapter > y {
            y = below_chapter.clamp(0.0, (h - pill_h).max(0.0));
        }
    }

    // The setup/results panel takes the middle 70% of a normal viewport.
    // Keep timed save feedback in the free space above its heading.
    if telemetry
        .championship_hud
        .as_ref()
        .is_some_and(|c| c.show_modal)
    {
        y = ((h * 0.15 - pill_h) * 0.5).max(0.0);
    }
    canvas.fill_rect(x + 2.0 * sc, y + 2.0 * sc, pill_w, pill_h, [0, 0, 0, 128]);
    canvas.fill_rect(x, y, pill_w, pill_h, COL_TOAST_MAHOGANY);
    let border_t = (1.4 * sc).max(1.0);
    canvas.stroke_rect(x, y, pill_w, pill_h, border_t, COL_BRASS_OUTER);
    if pill_w > 12.0 && pill_h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            x + inset,
            y + inset,
            (pill_w - 2.0 * inset).max(1.0),
            (pill_h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.55 {
        let tx = x + (pill_w - text_w) * 0.5;
        let ty = if font.is_some() {
            y + (pill_h - line_h) * 0.5
        } else {
            y + (pill_h - 7.0) * 0.5
        };
        canvas.draw_hud_text(tx, ty, &display, font, line_h, 1, COL_IVORY_BRIGHT, true);
    }
}

/// Dramatic 1930s Mafia dark-vignette `"KONEC HRY"` Game Over or `"ZATČEN"` Busted banner.
pub(super) fn draw_game_over_banner(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let busted = telemetry.busted;
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;

    // Dramatic dark-crimson (or police navy-crimson when busted) translucent scrim.
    let scrim_col = if busted {
        [8, 10, 22, 168]
    } else {
        [10, 5, 5, 162]
    };
    canvas.fill_rect(0.0, 0.0, w, h, scrim_col);

    // GM_GameFailed expands and re-centers its panel around the text
    // resolved from the mission. mafia-re 2a0d9f5 game/ui/g_m_func.cpp:1589-1614.
    let panel_width = if telemetry.campaign_failed {
        486.0
    } else {
        380.0
    };
    let banner_w = (panel_width * sc).min((w * 0.86).max(16.0)).max(10.0);
    let detail_font = hud_font(assets);
    let detail_h = (15.0 * sc).clamp(8.5, 28.0);
    let detail_scale = if sc >= 1.15 { 2 } else { 1 };
    let inner_w = (banner_w - 32.0 * sc).max(4.0);
    let mut lines = Vec::new();
    if let Some(reason) = telemetry.mission_failure_text.as_deref() {
        let max_chars = (inner_w / (6 * detail_scale) as f32).floor() as usize;
        for columns in (1..=max_chars).rev() {
            lines = wrap_hud_lines(reason, columns, 4);
            if lines
                .iter()
                .all(|line| measure_hud_text(line, detail_font, detail_h, detail_scale) <= inner_w)
            {
                break;
            }
        }
    }
    let row_height = detail_h + 4.0 * sc;
    let details_h = lines.len() as f32 * row_height;
    let banner_h = (98.0 * sc + details_h).min((h * 0.68).max(12.0)).max(8.0);
    let x = ((w - banner_w) * 0.5).clamp(0.0, (w - banner_w).max(0.0));
    let y = ((h - banner_h) * 0.5).clamp(0.0, (h - banner_h).max(0.0));

    // Drop shadow + deep crimson-mahogany (or police navy) banner body.
    canvas.fill_rect(
        x + 3.0 * sc,
        y + 3.5 * sc,
        banner_w,
        banner_h,
        [0, 0, 0, 175],
    );
    let body_bg = if busted {
        COL_POLICE_NAVY_WANTED_BG
    } else {
        COL_MISSION_BANNER_BG
    };
    canvas.fill_rect(x, y, banner_w, banner_h, body_bg);

    let outer_t = (2.0 * sc).max(1.0);
    canvas.stroke_rect(x, y, banner_w, banner_h, outer_t, COL_BRASS_OUTER);

    if banner_w > 18.0 && banner_h > 14.0 {
        let inset = outer_t + (2.5 * sc).max(1.0);
        let inner_w = (banner_w - 2.0 * inset).max(1.0);
        let inner_h = (banner_h - 2.0 * inset).max(1.0);
        let inner_bg = if busted {
            [36, 14, 34, 228]
        } else {
            COL_MISSION_BANNER_INNER
        };
        canvas.fill_rect(x + inset, y + inset, inner_w, inner_h, inner_bg);
        canvas.stroke_rect(
            x + inset,
            y + inset,
            inner_w,
            inner_h,
            (1.0 * sc).max(0.8),
            COL_BRASS_HIGHLIGHT,
        );
    }

    // Center gold hairline rule separating title and restart hint.
    let rule_y = y + banner_h - (39.0 * sc).min(banner_h * 0.40);
    let title_bottom = (rule_y - details_h).max(y);
    let rule_pad = (22.0 * sc).min(banner_w * 0.20);
    if banner_w > 2.0 * rule_pad + 4.0 {
        canvas.fill_rect(
            x + rule_pad,
            rule_y,
            banner_w - 2.0 * rule_pad,
            (1.2 * sc).max(1.0),
            COL_BRASS_OUTER,
        );
    }

    if sc >= 0.40 {
        let t_font = title_font(assets);
        let h_font = hud_font(assets);
        let title = if busted { "ZATČEN" } else { "KONEC HRY" };
        let subtitle = if telemetry.campaign_failed {
            "[R] OPAKOVAT MISI     [ESC] HLAVNÍ MENU"
        } else {
            "STISKNI R PRO RESTART"
        };

        let title_scale = if canvas.width >= 960 {
            (hud_bitmap_text_scale(canvas.width as u32, sc) + 1).min(6)
        } else if canvas.width >= 520 {
            2
        } else {
            1
        };
        let title_h = (26.0 * sc).clamp(12.0, 78.0);
        let title_w = measure_hud_text(title, t_font, title_h, title_scale);
        let title_x = x + (banner_w - title_w) * 0.5;
        let title_y = if t_font.is_some() {
            y + (title_bottom - y - title_h) * 0.5
        } else {
            y + (title_bottom - y - (7 * title_scale) as f32) * 0.5
        };
        canvas.draw_hud_text(
            title_x,
            title_y,
            title,
            t_font,
            title_h,
            title_scale,
            COL_BRASS_HIGHLIGHT,
            true,
        );

        for (i, text) in lines.iter().enumerate() {
            let width = measure_hud_text(text, detail_font, detail_h, detail_scale);
            canvas.draw_hud_text(
                x + (banner_w - width) * 0.5,
                title_bottom + i as f32 * row_height,
                text,
                detail_font,
                detail_h,
                detail_scale,
                COL_IVORY_BRIGHT,
                true,
            );
        }
        let sub_h = (12.5 * sc).clamp(8.5, 20.0);
        let sub_w = measure_hud_text(subtitle, h_font, sub_h, 1);
        let sub_x = x + (banner_w - sub_w) * 0.5;
        let sub_y = if h_font.is_some() {
            rule_y + ((y + banner_h) - rule_y - sub_h) * 0.5
        } else {
            rule_y + ((y + banner_h) - rule_y - 7.0) * 0.5
        };
        canvas.draw_hud_text(
            sub_x,
            sub_y,
            subtitle,
            h_font,
            sub_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

#[derive(Clone, Debug)]
pub(super) struct MissionBannerGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) pad_y: f32,
    pub(super) text_scale: i32,
    pub(super) line_step: i32,
    pub(super) lines: Vec<String>,
}

pub(super) fn mission_banner_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<MissionBannerGeometry> {
    let raw = telemetry.mission_banner.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (16.0 * sc).max(4.0);
    let pad_y = (8.0 * sc).max(2.0);

    // Keep within the top-center corridor so we do not collide with the radar or objective card.
    let radar_right = layout.radar_cx + layout.radar_outer_r + (12.0 * sc).max(2.0);
    let mut corridor_w = (w - 2.0 * radar_right).max(w * 0.44);
    if layout.safe_x > 0.0 && telemetry.objective_text.is_some() {
        let obj_sc = race::scale(w, h);
        let obj_w = (310.0 * obj_sc).min(0.32 * w);
        let obj_left = (w - layout.safe_x - 16.0 * obj_sc - obj_w).max(0.0);
        let obj_corridor = ((obj_left - (8.0 * sc).max(2.0)) * 2.0 - w).max(w * 0.24);
        corridor_w = corridor_w.min(obj_corridor);
    }
    let max_banner_w = corridor_w.min((w - 2.0 * margin).max(16.0));
    let inner_w = (max_banner_w - 2.0 * pad_x).max(8.0);

    let target_scale = hud_bitmap_text_scale(width, sc);
    let single_w_scaled = text_width_px(&cleaned, target_scale) as f32;
    let text_scale = if target_scale > 1 && single_w_scaled <= inner_w {
        target_scale
    } else if width >= 960 && (text_width_px(&cleaned, 2) as f32) <= inner_w {
        2
    } else {
        1
    };
    let char_step = (6 * text_scale) as f32;
    let max_chars = ((inner_w / char_step).floor() as usize).max(6);
    let lines = wrap_hud_lines(&cleaned, max_chars, 2);
    if lines.is_empty() {
        return None;
    }

    let max_line_w = lines
        .iter()
        .map(|l| text_width_px(l, text_scale) as f32)
        .fold(0.0f32, f32::max);
    let min_banner_w = (140.0 * sc).min(max_banner_w);
    let banner_w =
        (max_line_w + 2.0 * pad_x + (16.0 * sc).max(4.0)).clamp(min_banner_w, max_banner_w);

    let line_h = (7 * text_scale) as f32;
    let line_gap = (4.0 * sc).max(2.0);
    let line_step = (line_h + line_gap).round() as i32;
    let text_block_h = if sc >= 0.55 {
        line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32)
    } else {
        (8.0 * sc).max(4.0)
    };
    let banner_h = (text_block_h + 2.0 * pad_y).min((h * 0.24).max(10.0));

    let x = ((w - banner_w) * 0.5).clamp(0.0, (w - banner_w).max(0.0));
    let base_y =
        if let Some(top_bottom) = top_center_status_bottom(width, height, layout, telemetry) {
            top_bottom + (8.0 * sc).max(2.0)
        } else {
            margin
        };
    let y = base_y.clamp(0.0, (h - banner_h).max(0.0));

    Some(MissionBannerGeometry {
        x,
        y,
        w: banner_w,
        h: banner_h,
        pad_y,
        text_scale,
        line_step,
        lines,
    })
}

pub(super) fn draw_mission_banner(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        mission_banner_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;

    // Soft drop shadow + 1930s crimson-mahogany banner backing.
    canvas.fill_rect(
        geom.x + 2.5 * sc,
        geom.y + 2.5 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 145],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_MISSION_BANNER_BG);

    // Double antique-gold Art Deco frame.
    let outer_t = (2.0 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_HIGHLIGHT);
    if geom.w > 14.0 && geom.h > 12.0 {
        let inset = outer_t + (1.8 * sc).max(1.0);
        let inner_w = (geom.w - 2.0 * inset).max(1.0);
        let inner_h = (geom.h - 2.0 * inset).max(1.0);
        canvas.fill_rect(
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            COL_MISSION_BANNER_INNER,
        );
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            (1.0 * sc).max(0.7),
            COL_BRASS_OUTER,
        );
    }

    // Flanking antique-gold Art Deco diamonds when banner is wide enough.
    if geom.w >= 80.0 * sc && geom.h >= 16.0 * sc {
        let diam_r = (3.2 * sc).max(1.4);
        let cy = geom.y + geom.h * 0.5;
        let left_x = geom.x + (11.0 * sc).max(5.0);
        let right_x = geom.x + geom.w - (11.0 * sc).max(5.0);
        canvas.fill_diamond_clipped_aa(
            left_x,
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            left_x,
            cy,
            diam_r + 2.0,
        );
        canvas.fill_diamond_clipped_aa(
            right_x,
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            right_x,
            cy,
            diam_r + 2.0,
        );
    }

    if sc >= 0.55 {
        let font = title_font(assets);
        let line_h = if geom.text_scale >= 2 {
            (18.0 * sc).clamp(11.0, 72.0)
        } else {
            (13.0 * sc).clamp(9.0, 42.0)
        };
        let step = if font.is_some() {
            line_h.max(geom.line_step as f32)
        } else {
            geom.line_step as f32
        };
        let start_y = geom.y + geom.pad_y;
        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = measure_hud_text(line, font, line_h, geom.text_scale);
            let tx = geom.x + (geom.w - lw) * 0.5;
            let ty = start_y + (idx as f32) * step;
            canvas.draw_hud_text(
                tx,
                ty,
                line,
                font,
                line_h,
                geom.text_scale,
                COL_IVORY_BRIGHT,
                true,
            );
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct ChapterBannerGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) pad_y: f32,
    pub(super) text_scale: i32,
    pub(super) line_step: i32,
    pub(super) lines: Vec<String>,
}

pub(super) fn chapter_banner_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<ChapterBannerGeometry> {
    let raw = telemetry.chapter_banner.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (18.0 * sc).max(4.0);
    let pad_y = (8.0 * sc).max(2.0);

    let radar_right = layout.radar_cx + layout.radar_outer_r + (12.0 * sc).max(2.0);
    let mut corridor_w = (w - 2.0 * radar_right).min(w * 0.46).max(w * 0.36);
    if layout.safe_x > 0.0 && telemetry.objective_text.is_some() {
        let obj_sc = race::scale(w, h);
        let obj_w = (310.0 * obj_sc).min(0.32 * w);
        let obj_left = (w - layout.safe_x - 16.0 * obj_sc - obj_w).max(0.0);
        let obj_corridor = ((obj_left - (8.0 * sc).max(2.0)) * 2.0 - w).max(w * 0.24);
        corridor_w = corridor_w.min(obj_corridor);
    }
    let max_banner_w = corridor_w.min((w - 2.0 * margin).max(16.0));
    let inner_w = (max_banner_w - 2.0 * pad_x).max(8.0);

    let target_scale = hud_bitmap_text_scale(width, sc);
    let single_w_scaled = text_width_px(&cleaned, target_scale) as f32;
    let text_scale = if target_scale > 1 && single_w_scaled <= inner_w {
        target_scale
    } else if width >= 960 && (text_width_px(&cleaned, 2) as f32) <= inner_w {
        2
    } else {
        1
    };
    let char_step = (6 * text_scale) as f32;
    let max_chars = ((inner_w / char_step).floor() as usize).max(6);
    let lines = wrap_hud_lines(&cleaned, max_chars, 2);
    if lines.is_empty() {
        return None;
    }

    let max_line_w = lines
        .iter()
        .map(|l| text_width_px(l, text_scale) as f32)
        .fold(0.0f32, f32::max);
    let min_banner_w = (160.0 * sc).min(max_banner_w);
    let banner_w =
        (max_line_w + 2.0 * pad_x + (18.0 * sc).max(4.0)).clamp(min_banner_w, max_banner_w);

    let line_h = (7 * text_scale) as f32;
    let line_gap = (4.0 * sc).max(2.0);
    let line_step = (line_h + line_gap).round() as i32;
    let text_block_h = if sc >= 0.55 {
        line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32)
    } else {
        (8.0 * sc).max(4.0)
    };
    let banner_h = (text_block_h + 2.0 * pad_y).min((h * 0.24).max(10.0));

    let x = ((w - banner_w) * 0.5).clamp(0.0, (w - banner_w).max(0.0));
    let base_y = if let Some(mb) = mission_banner_geometry(width, height, layout, telemetry) {
        mb.y + mb.h + (8.0 * sc).max(2.0)
    } else if let Some(top_bottom) = top_center_status_bottom(width, height, layout, telemetry) {
        top_bottom + (8.0 * sc).max(2.0)
    } else {
        margin + (4.0 * sc).max(1.0)
    };
    let y = base_y.clamp(0.0, (h - banner_h).max(0.0));

    Some(ChapterBannerGeometry {
        x,
        y,
        w: banner_w,
        h: banner_h,
        pad_y,
        text_scale,
        line_step,
        lines,
    })
}

/// Prestigious 1930s Mafia chapter title / chapter-complete banner plate.
pub(super) fn draw_chapter_banner(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        chapter_banner_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;

    canvas.fill_rect(
        geom.x + 2.5 * sc,
        geom.y + 3.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 152],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_CHAPTER_BANNER_BG);

    let outer_t = (2.0 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_HIGHLIGHT);
    if geom.w > 14.0 && geom.h > 12.0 {
        let inset = outer_t + (2.0 * sc).max(1.0);
        let inner_w = (geom.w - 2.0 * inset).max(1.0);
        let inner_h = (geom.h - 2.0 * inset).max(1.0);
        canvas.fill_rect(
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            COL_CHAPTER_BANNER_INNER,
        );
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            (1.0 * sc).max(0.7),
            COL_BRASS_OUTER,
        );
    }

    // Flanking antique-gold Art Deco diamonds.
    if geom.w >= 84.0 * sc && geom.h >= 16.0 * sc {
        let diam_r = (3.4 * sc).max(1.4);
        let cy = geom.y + geom.h * 0.5;
        let left_x = geom.x + (12.0 * sc).max(5.0);
        let right_x = geom.x + geom.w - (12.0 * sc).max(5.0);
        canvas.fill_diamond_clipped_aa(
            left_x,
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            left_x,
            cy,
            diam_r + 2.0,
        );
        canvas.fill_diamond_clipped_aa(
            right_x,
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            right_x,
            cy,
            diam_r + 2.0,
        );
    }

    if sc >= 0.55 {
        let font = title_font(assets);
        let line_h = if geom.text_scale >= 2 {
            (17.0 * sc).clamp(11.0, 72.0)
        } else {
            (13.0 * sc).clamp(9.0, 42.0)
        };
        let step = if font.is_some() {
            line_h.max(geom.line_step as f32)
        } else {
            geom.line_step as f32
        };
        let start_y = geom.y + geom.pad_y;
        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = measure_hud_text(line, font, line_h, geom.text_scale);
            let tx = geom.x + (geom.w - lw) * 0.5;
            let ty = start_y + (idx as f32) * step;
            canvas.draw_hud_text(
                tx,
                ty,
                line,
                font,
                line_h,
                geom.text_scale,
                COL_BRASS_HIGHLIGHT,
                true,
            );
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct InteractionPromptGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) display: String,
}

pub(super) fn is_modal_or_map_open(telemetry: &LiveHudTelemetry) -> bool {
    telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
        || telemetry.scene_selector.is_some()
        || telemetry.full_map_open
}

#[derive(Clone, Debug)]
pub(super) struct LockpickBarGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) track_x: f32,
    pub(super) track_y: f32,
    pub(super) track_w: f32,
    pub(super) track_h: f32,
    pub(super) progress: f32,
}

pub(super) fn lockpick_bar_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<LockpickBarGeometry> {
    let raw_progress = telemetry.lockpick_progress?;
    if width == 0
        || height == 0
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return None;
    }

    let progress = sanitize_unit(raw_progress);
    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (12.0 * sc).max(2.0);
    let avail_w = (w - 2.0 * margin).max(8.0);
    let panel_w = (w * 0.32)
        .clamp((110.0 * sc).min(avail_w), avail_w)
        .max(8.0);
    let panel_h = (42.0 * sc).min((h * 0.18).max(8.0)).max(8.0);
    let x = ((w - panel_w) * 0.5).clamp(0.0, (w - panel_w).max(0.0));

    let gap = (8.0 * sc).max(2.0);
    let mut y = (h * 0.78 - panel_h * 0.5).clamp(0.0, (h - panel_h).max(0.0));
    if let Some(sub) = subtitle_bar_geometry(width, height, layout, telemetry) {
        let max_y = (sub.y - gap - panel_h).max(0.0);
        if y > max_y {
            y = max_y;
        }
    }

    let pad_x = (12.0 * sc).max(2.0).min(panel_w * 0.25);
    let track_x = x + pad_x;
    let track_w = (panel_w - 2.0 * pad_x).max(4.0);
    let track_h = (11.0 * sc).min(panel_h * 0.34).max(2.5);
    let track_y = (y + panel_h - (7.0 * sc).max(2.0) - track_h)
        .clamp(y + 1.0, (y + panel_h - track_h).max(y));

    Some(LockpickBarGeometry {
        x,
        y,
        w: panel_w,
        h: panel_h,
        track_x,
        track_y,
        track_w,
        track_h,
        progress,
    })
}

/// Authentic Mafia 1 `INDF_THIEF` lockpick progress bar centered above the
/// subtitle bar (`y ≈ 78%`, width `32%`) with dark 1930s parchment/charcoal
/// backing, double gold-brass border, smooth crimson-to-amber fill bar, and
/// Czech label `"PÁČENÍ ZÁMKU..."`.
pub(super) fn draw_lockpick_progress_bar(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        lockpick_bar_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;

    // Soft drop shadow + dark 1930s parchment/charcoal backing.
    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 148],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, [26, 20, 15, 234]);

    // Double gold-brass Art-Deco border.
    let outer_t = (1.8 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_HIGHLIGHT);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(0.8);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.9 * sc).max(0.6),
            COL_BRASS_OUTER,
        );
    }

    // Czech label `"PÁČENÍ ZÁMKU..."` centered above the progress bar track.
    if sc >= 0.45 && geom.h >= 18.0 {
        let label = "PÁČENÍ ZÁMKU...";
        let font = hud_font(assets);
        let line_h = (12.5 * sc).clamp(8.5, 42.0);
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = (geom.x + (geom.w - tw) * 0.5)
            .clamp(geom.x + 2.0, (geom.x + geom.w - 2.0).max(geom.x + 2.0));
        let top_space = (geom.track_y - geom.y).max(line_h);
        let ty = if font.is_some() {
            geom.y + ((top_space - line_h) * 0.5).max(2.0 * sc)
        } else {
            geom.y + ((top_space - 7.0) * 0.5).max(2.0 * sc)
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_IVORY_BRIGHT, true);
    }

    // Recessed progress bar track + crimson-to-amber gradient fill.
    canvas.fill_rect(
        geom.track_x,
        geom.track_y,
        geom.track_w,
        geom.track_h,
        COL_PANEL_RECESS,
    );
    canvas.stroke_rect(
        geom.track_x - 1.0,
        geom.track_y - 1.0,
        geom.track_w + 2.0,
        geom.track_h + 2.0,
        (1.0 * sc).max(0.8),
        COL_BRASS_SHADOW,
    );

    if geom.progress > 0.001 {
        let fill_w = (geom.track_w * geom.progress).clamp(1.0, geom.track_w);
        let cols = (fill_w.ceil() as i32).max(1);
        let inv_track = geom.track_w.max(1.0).recip();
        for c in 0..cols {
            let cx = geom.track_x + c as f32;
            let sw = ((geom.track_x + fill_w) - cx).clamp(0.0, 1.0);
            if sw <= 0.0 {
                break;
            }
            let t = ((c as f32 + 0.5) * inv_track).clamp(0.0, 1.0);
            let col = [
                lerp_u8(186, 238, t),
                lerp_u8(28, 174, t),
                lerp_u8(22, 48, t),
                248,
            ];
            canvas.fill_rect(cx, geom.track_y, sw, geom.track_h, col);
        }
        // Subtle specular amber highlight along the top edge of the fill.
        let hi_h = (2.0 * sc).max(1.0).min(geom.track_h * 0.35);
        canvas.fill_rect(
            geom.track_x,
            geom.track_y,
            fill_w,
            hi_h,
            [255, 224, 152, 92],
        );
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct CrouchBadgeGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
}

pub(super) fn crouch_badge_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) -> Option<CrouchBadgeGeometry> {
    if !telemetry.crouching
        || telemetry.in_car
        || width == 0
        || height == 0
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let gap = (8.0 * sc).max(2.0);
    let font = hud_font(assets);
    let line_h = (11.5 * sc).clamp(8.5, 42.0);
    let tw = measure_hud_text("KRČENÍ", font, line_h, 1);
    let pad_x = (10.0 * sc).max(2.0);
    let badge_w = (tw + 2.0 * pad_x)
        .max(66.0 * sc)
        .min((w * 0.28).max(12.0))
        .max(8.0);
    let badge_h = (24.0 * sc).min((h * 0.14).max(6.0)).max(6.0);

    let health_right = if assets.and_then(|a| a.int_hud.as_ref()).is_some() {
        let plate_w = (204.0 * sc).min((w * 0.46).max(12.0));
        layout.card_x.clamp(0.0, (w - plate_w).max(0.0)) + plate_w
    } else {
        layout.card_x + layout.card_w
    };
    let x = (health_right + gap).clamp(0.0, (w - badge_w).max(0.0));
    let y = (h - margin - badge_h).clamp(0.0, (h - badge_h).max(0.0));

    Some(CrouchBadgeGeometry {
        x,
        y,
        w: badge_w,
        h: badge_h,
    })
}

/// Clean 1930s `"KRČENÍ"` stance badge rendered next to Tommy's bottom-left
/// health/weapon plate while crouching on foot.
pub(super) fn draw_crouch_stance_badge(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) = crouch_badge_geometry(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        assets,
    ) else {
        return;
    };
    let sc = layout.scale;

    canvas.fill_rect(
        geom.x + 1.5 * sc,
        geom.y + 1.5 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 128],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_PANEL_BG);

    let border_t = (1.4 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, border_t, COL_BRASS_OUTER);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.50 {
        let label = "KRČENÍ";
        let font = hud_font(assets);
        let line_h = (11.5 * sc).clamp(8.5, 42.0);
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_BRASS_HIGHLIGHT, true);
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct TramBadgeGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
}

pub(super) fn tram_badge_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) -> Option<TramBadgeGeometry> {
    if !telemetry.in_tram
        || width == 0
        || height == 0
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (14.0 * sc).max(3.0);
    let badge_h = (26.0 * sc).min((h * 0.14).max(6.0)).max(6.0);

    let label = "TRAMVAJ  [E] Vystoupit";
    let font = hud_font(assets);
    let line_h = (12.5 * sc).clamp(8.5, 42.0);
    let tw = measure_hud_text(label, font, line_h, 1);
    let max_w = (w - 2.0 * margin).max(12.0);
    let badge_w = (tw + 2.0 * pad_x + (10.0 * sc).max(2.0))
        .max((150.0 * sc).min(max_w))
        .min(max_w)
        .max(8.0);
    let x = ((w - badge_w) * 0.5).clamp(0.0, (w - badge_w).max(0.0));

    let mut y = (18.0 * sc).clamp(0.0, (h - badge_h).max(0.0));
    if let Some(top_bottom) = top_center_status_bottom(width, height, layout, telemetry) {
        let below = top_bottom + (6.0 * sc).max(2.0);
        if below > y {
            y = below.clamp(0.0, (h - badge_h).max(0.0));
        }
    }
    if let Some(banner) = mission_banner_geometry(width, height, layout, telemetry) {
        let below = banner.y + banner.h + (6.0 * sc).max(2.0);
        if below > y {
            y = below.clamp(0.0, (h - badge_h).max(0.0));
        }
    }
    if let Some(chapter) = chapter_banner_geometry(width, height, layout, telemetry) {
        let below = chapter.y + chapter.h + (6.0 * sc).max(2.0);
        if below > y {
            y = below.clamp(0.0, (h - badge_h).max(0.0));
        }
    }

    Some(TramBadgeGeometry {
        x,
        y,
        w: badge_w,
        h: badge_h,
    })
}

/// Clean top-center `"TRAMVAJ  [E] Vystoupit"` indicator displayed while
/// riding a Lost Heaven streetcar.
pub(super) fn draw_tram_riding_badge(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) = tram_badge_geometry(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        assets,
    ) else {
        return;
    };
    let sc = layout.scale;

    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 136],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, [16, 22, 28, 232]);

    let border_t = (1.5 * sc).max(1.0);
    canvas.stroke_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_BRASS_HIGHLIGHT,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if geom.w >= 54.0 * sc && geom.h >= 12.0 * sc {
        let pip_r = (2.2 * sc).max(0.9);
        let cy = geom.y + geom.h * 0.5;
        canvas.fill_circle_aa(
            geom.x + (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_RADAR_TRAM_STEEL_BLUE,
        );
        canvas.fill_circle_aa(
            geom.x + geom.w - (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_RADAR_TRAM_STEEL_BLUE,
        );
    }

    if sc >= 0.50 {
        let label = "TRAMVAJ  [E] Vystoupit";
        let font = hud_font(assets);
        let line_h = (12.5 * sc).clamp(8.5, 42.0);
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_IVORY_BRIGHT, true);
    }
}

pub(super) fn interaction_prompt_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) -> Option<InteractionPromptGeometry> {
    if telemetry.lockpick_progress.is_some()
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return None;
    }
    let raw = telemetry.interaction_prompt.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (14.0 * sc).max(3.0);
    let gap = (8.0 * sc).max(2.0);
    let pill_h = (26.0 * sc).min((h * 0.16).max(6.0)).max(6.0);
    let max_w = (w * 0.54)
        .min(540.0 * sc)
        .max(16.0)
        .min((w - 2.0 * margin).max(12.0));

    let font = hud_font(assets);
    let line_h = (13.0 * sc).clamp(9.0, 42.0);
    let max_chars = (((max_w - 2.0 * pad_x).max(6.0)) / 6.0).floor() as usize;
    let first_line = cleaned.lines().next().unwrap_or(&cleaned);
    let display = truncate_with_ellipsis(first_line, max_chars.max(6));
    let text_w = measure_hud_text(&display, font, line_h, 1);

    let pill_w = (text_w + 2.0 * pad_x + (10.0 * sc).max(2.0))
        .max((136.0 * sc).min(max_w))
        .min(max_w)
        .max(8.0);
    let x = ((w - pill_w) * 0.5).clamp(0.0, (w - pill_w).max(0.0));

    // Anchor cleanly around y ≈ 83% above the subtitle bar (whether present or absent).
    let target_y = (h * 0.83 - pill_h * 0.5).clamp(0.0, (h - pill_h).max(0.0));
    let y = if let Some(sub) = subtitle_bar_geometry(width, height, layout, telemetry) {
        let mut sub_top = sub.y;
        if font.is_some() {
            let sub_line_h = (20.0 * sc).clamp(11.0, 72.0);
            let sub_gap = (4.0 * sc).max(2.0);
            let total_h = sub_line_h * (sub.lines.len() as f32)
                + sub_gap * (sub.lines.len().saturating_sub(1) as f32);
            let font_top = (h - (20.0 * sc).max(4.0) - total_h).max(0.0);
            sub_top = sub_top.min(font_top);
        }
        (sub_top - gap - pill_h)
            .min(target_y)
            .clamp(0.0, (h - pill_h).max(0.0))
    } else {
        target_y
    };

    Some(InteractionPromptGeometry {
        x,
        y,
        w: pill_w,
        h: pill_h,
        display,
    })
}

/// Contextual interaction prompt pill rendered cleanly above the subtitle bar
/// (e.g. `"[G] Lékárnička (+50 HP)"` or `"[Enter] Další kapitola -> ..."`).
pub(super) fn draw_interaction_prompt(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) = interaction_prompt_geometry(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        assets,
    ) else {
        return;
    };
    let sc = layout.scale;

    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 138],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_PROMPT_PILL_BG);

    let border_t = (1.5 * sc).max(1.0);
    canvas.stroke_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_BRASS_HIGHLIGHT,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    // Subtle flanking gold pips when wide enough.
    if geom.w >= 54.0 * sc && geom.h >= 12.0 * sc {
        let pip_r = (2.0 * sc).max(0.9);
        let cy = geom.y + geom.h * 0.5;
        canvas.fill_circle_aa(geom.x + (7.5 * sc).max(3.0), cy, pip_r, COL_BRASS_HIGHLIGHT);
        canvas.fill_circle_aa(
            geom.x + geom.w - (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_BRASS_HIGHLIGHT,
        );
    }

    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (13.0 * sc).clamp(9.0, 42.0);
        let tw = measure_hud_text(&geom.display, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        canvas.draw_hud_text(
            tx,
            ty,
            &geom.display,
            font,
            line_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

pub(super) fn city_service_prompt_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) -> Option<InteractionPromptGeometry> {
    if telemetry.lockpick_progress.is_some()
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return None;
    }
    let raw = telemetry.city_service_prompt.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (14.0 * sc).max(3.0);
    let gap = (8.0 * sc).max(2.0);
    let pill_h = (26.0 * sc).min((h * 0.16).max(6.0)).max(6.0);
    let max_w = (w * 0.54)
        .min(540.0 * sc)
        .max(16.0)
        .min((w - 2.0 * margin).max(12.0));

    let font = hud_font(assets);
    let line_h = (13.0 * sc).clamp(9.0, 42.0);
    let max_chars = (((max_w - 2.0 * pad_x).max(6.0)) / 6.0).floor() as usize;
    let first_line = cleaned.lines().next().unwrap_or(&cleaned);
    let display = truncate_with_ellipsis(first_line, max_chars.max(6));
    let text_w = measure_hud_text(&display, font, line_h, 1);

    let pill_w = (text_w + 2.0 * pad_x + (10.0 * sc).max(2.0))
        .max((136.0 * sc).min(max_w))
        .min(max_w)
        .max(8.0);
    let x = ((w - pill_w) * 0.5).clamp(0.0, (w - pill_w).max(0.0));

    let y = if let Some(interact) =
        interaction_prompt_geometry(width, height, layout, telemetry, assets)
    {
        (interact.y - gap - pill_h).clamp(0.0, (h - pill_h).max(0.0))
    } else {
        let target_y = (h * 0.83 - pill_h * 0.5).clamp(0.0, (h - pill_h).max(0.0));
        if let Some(sub) = subtitle_bar_geometry(width, height, layout, telemetry) {
            let mut sub_top = sub.y;
            if font.is_some() {
                let sub_line_h = (20.0 * sc).clamp(11.0, 72.0);
                let sub_gap = (4.0 * sc).max(2.0);
                let total_h = sub_line_h * (sub.lines.len() as f32)
                    + sub_gap * (sub.lines.len().saturating_sub(1) as f32);
                let font_top = (h - (20.0 * sc).max(4.0) - total_h).max(0.0);
                sub_top = sub_top.min(font_top);
            }
            (sub_top - gap - pill_h)
                .min(target_y)
                .clamp(0.0, (h - pill_h).max(0.0))
        } else {
            target_y
        }
    };

    Some(InteractionPromptGeometry {
        x,
        y,
        w: pill_w,
        h: pill_h,
        display,
    })
}

/// 1930s Mafia city service interaction pill rendered in the bottom-center
/// prompt slot (just above `interaction_prompt`, or in its slot when absent),
/// for gas stations (`[E] Natankovat plnou nádrž ($25)`), Salieri's garage
/// (`[G] Salieriho garáž`), and Yellow Pete's armory (`[B] Zbrojnice Yellow Pete`).
pub(super) fn draw_city_service_prompt(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) = city_service_prompt_geometry(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        assets,
    ) else {
        return;
    };
    let sc = layout.scale;

    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 142],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_PROMPT_PILL_BG);

    let border_t = (1.5 * sc).max(1.0);
    canvas.stroke_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_BRASS_HIGHLIGHT,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if geom.w >= 54.0 * sc && geom.h >= 12.0 * sc {
        let pip_r = (2.0 * sc).max(0.9);
        let cy = geom.y + geom.h * 0.5;
        canvas.fill_circle_aa(geom.x + (7.5 * sc).max(3.0), cy, pip_r, COL_BRASS_HIGHLIGHT);
        canvas.fill_circle_aa(
            geom.x + geom.w - (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_BRASS_HIGHLIGHT,
        );
    }

    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (13.0 * sc).clamp(9.0, 42.0);
        let tw = measure_hud_text(&geom.display, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        canvas.draw_hud_text(
            tx,
            ty,
            &geom.display,
            font,
            line_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}
