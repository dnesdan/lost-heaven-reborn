//! Mission objective presentation shared by the live HUD and the city map.
#![forbid(unsafe_code)]

use super::*;
use glam::Vec2;

#[cfg(test)]
mod tests;

/// Keep measurement and rendering on the same bitmap metrics, including the
/// integer-sized 5x7 fallback. Never discard the tail of an unbroken word.
#[derive(Clone, Copy)]
struct Lettering<'a> {
    font: Option<&'a MafiaBitmapFont>,
    height: f32,
    scale: i32,
}

impl<'a> Lettering<'a> {
    fn new(font: Option<&'a MafiaBitmapFont>, height: f32) -> Self {
        Self {
            font,
            height,
            scale: ((height / 8.0).floor() as i32).max(1),
        }
    }

    fn width(self, text: &str) -> f32 {
        measure_hud_text(text, self.font, self.height, self.scale)
    }

    fn draw(self, canvas: &mut Canvas<'_>, x: f32, y: f32, text: &str, color: [u8; 4]) {
        let dy = if self.font.is_some() {
            0.0
        } else {
            (self.height - (7 * self.scale) as f32) * 0.5
        };
        canvas.draw_hud_text(
            x,
            y + dy,
            text,
            self.font,
            self.height,
            self.scale,
            color,
            true,
        );
    }

    fn wrap(self, text: &str, width: f32) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.lines() {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                if !line.is_empty() {
                    let start = line.len();
                    line.push(' ');
                    line.push_str(word);
                    if self.width(&line) <= width {
                        continue;
                    }
                    line.truncate(start);
                    lines.push(std::mem::take(&mut line));
                }
                if self.width(word) <= width {
                    line.push_str(word);
                    continue;
                }
                for ch in word.chars() {
                    line.push(ch);
                    if line.len() > ch.len_utf8() && self.width(&line) > width {
                        line.pop();
                        lines.push(std::mem::take(&mut line));
                        line.push(ch);
                    }
                }
            }
            if !line.is_empty() {
                lines.push(line);
            }
        }
        lines
    }

    fn ellipsize(self, line: &mut String, width: f32) {
        while !line.is_empty() && (line.ends_with(' ') || self.width(&format!("{line}...")) > width)
        {
            line.pop();
        }
        if self.width("...") <= width {
            line.push_str("...");
        }
    }
}

/// The script can put a line break inside one entry. Only the blank line
/// inserted between entries by the resolver starts a new numbered objective.
fn entries(hud: &LiveHudTelemetry) -> Vec<String> {
    hud.objective_text
        .as_deref()
        .unwrap_or_default()
        .split("\n\n")
        .map(clean_hud_localized_text)
        .filter(|s| !s.is_empty())
        .collect()
}

fn card_top(
    width: u32,
    height: u32,
    layout: &HudLayout,
    hud: &LiveHudTelemetry,
    x: f32,
    margin: f32,
    font: Option<&MafiaBitmapFont>,
) -> f32 {
    let sc = layout.scale;
    let gap = 8.0 * sc;
    let available = (x - gap) * 2.0 - width as f32;
    let mut y = margin;
    if hud.cash_usd.is_some() {
        y += 26.0 * sc;
    }
    let mut bottom = top_center_status_bottom(width, height, layout, hud).unwrap_or_default();
    let police_width = hud.police_prompt.as_deref().map_or(0.0, |text| {
        measure_hud_text(text, font, 12.5 * sc, 1) + 40.0 * sc
    });
    if available < (240.0 * sc).max(police_width) {
        y = y.max(bottom + gap);
    }
    let banner = mission_banner_geometry(width, height, layout, hud)
        .map(|g| (g.w, g.y + g.h))
        .or_else(|| chapter_banner_geometry(width, height, layout, hud).map(|g| (g.w, g.y + g.h)));
    if let Some((w, end)) = banner {
        bottom = end;
        if w > available {
            y = y.max(bottom + gap);
        }
    }
    if let Some(text) = hud
        .status_toast
        .as_deref()
        .filter(|_| hud.vehicle_fire_warning_ms.is_none())
    {
        let toast = measure_hud_text(text, font, 12.5 * sc, 1) + 28.0 * sc;
        if toast.max(120.0 * sc) > available {
            y = y.max((78.0 * sc).max(bottom + gap) + 26.0 * sc + gap);
        }
    }
    y
}

pub(super) fn card_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    hud: &LiveHudTelemetry,
    font: Option<&MafiaBitmapFont>,
) -> Option<ObjectiveCardGeometry> {
    if hud.championship_hud.is_some() || hud.full_map_open || hud.objective_text.is_none() {
        return None;
    }
    let mut entries = entries(hud);
    let count = entries.len();
    let first = entries.first_mut()?;
    let (w, h) = (width as f32, height as f32);
    let sc = race::scale(w, h);
    let margin = 16.0 * sc;
    let card_w = (310.0 * sc).min(0.32 * w);
    let pad_x = 11.0 * sc;
    let inner_w = card_w - 2.0 * pad_x;
    let x = (w - margin - card_w - layout.safe_x).max(0.0);
    let y = card_top(width, height, layout, hud, x, margin, font);
    let body = Lettering::new(font, 16.0 * sc);
    let header = Lettering::new(font, 13.0 * sc);
    let mut label = if count == 1 {
        "ÚKOL".into()
    } else {
        format!("ÚKOLY ({count})")
    };
    let distance = hud
        .objective_distance_m
        .filter(|d| d.is_finite() && *d >= 0.0)
        .map(|d| format!(" ({} m)", d.round() as u32));
    let mut hint = count > 1;
    let lines = if count == 1 {
        if let Some(suffix) = &distance {
            first.push_str(suffix);
        }
        let mut lines = body.wrap(first, inner_w);
        if lines.len() > 3 {
            hint = true;
            lines.truncate(3);
            body.ellipsize(&mut lines[2], inner_w);
        }
        lines
    } else {
        // A long first task must never crowd out the next two.
        entries
            .iter()
            .take(3)
            .enumerate()
            .map(|(i, entry)| {
                let mut line = format!("{}. ", i + 1);
                let text = entry.replace('\n', " ");
                let mut lines = body.wrap(&text, inner_w - body.width(&line)).into_iter();
                if let Some(first) = lines.next() {
                    line.push_str(&first);
                }
                if lines.next().is_some() || body.width(&line) > inner_w {
                    body.ellipsize(&mut line, inner_w);
                }
                line
            })
            .collect()
    };
    if hint {
        if let Some(suffix) = distance {
            // Leave room for at least the short map shortcut on a narrow HUD.
            let reserve = if hud.race_route.is_none() {
                header.width("M") + 8.0 * sc
            } else {
                0.0
            };
            let with_distance = format!("{label}{suffix}");
            if header.width(&with_distance) + reserve <= inner_w {
                label = with_distance;
            }
        }
    }
    let mut keys = "";
    if hint && hud.race_route.is_none() {
        for option in ["M / TAB", "M"] {
            if header.width(&label) + header.width(option) + 8.0 * sc <= inner_w {
                keys = option;
                break;
            }
        }
    }
    let header_h = 27.0 * sc;
    let line_step = 20.0 * sc;
    let card_h = header_h + 14.0 * sc + line_step * lines.len() as f32;
    Some(ObjectiveCardGeometry {
        x,
        y,
        w: card_w,
        h: card_h,
        pad_x,
        header_h,
        line_step,
        lines,
        label,
        map_keys: keys,
        sc,
    })
}

pub(super) fn draw_card_text(
    canvas: &mut Canvas<'_>,
    geom: &ObjectiveCardGeometry,
    font: Option<&MafiaBitmapFont>,
) {
    let sc = geom.sc;
    if sc < 0.55 {
        return;
    }
    let header = Lettering::new(font, 13.0 * sc);
    let body = Lettering::new(font, 16.0 * sc);
    let x = geom.x + geom.pad_x;
    let y = geom.y + 7.0 * sc;
    let inner_w = geom.w - 2.0 * geom.pad_x;
    if header.width(&geom.label) <= inner_w {
        header.draw(canvas, x, y, &geom.label, COL_BRASS_HIGHLIGHT);
    }
    if !geom.map_keys.is_empty() {
        header.draw(
            canvas,
            x + inner_w - header.width(geom.map_keys),
            y,
            geom.map_keys,
            COL_CREAM_MUTED,
        );
    }
    for (i, line) in geom.lines.iter().enumerate() {
        let y = geom.y + geom.header_h + 7.0 * sc + i as f32 * geom.line_step;
        body.draw(canvas, x, y, line, COL_IVORY_BRIGHT);
    }
}

struct MapList<'a> {
    body: Lettering<'a>,
    title: String,
    lines: Vec<(usize, String)>,
    column_w: f32,
    gutter: f32,
    step: f32,
    page_size: usize,
}

impl<'a> MapList<'a> {
    fn layout(
        hud: &LiveHudTelemetry,
        font: Option<&'a MafiaBitmapFont>,
        w: f32,
        h: f32,
        sc: f32,
    ) -> Option<Self> {
        let entries = entries(hud);
        if entries.is_empty() || w < 190.0 || h < 76.0 {
            return None;
        }
        let column_w = (w * 0.42).min(450.0 * sc);
        let title = format!("ÚKOLY ({})", entries.len());
        // Keep the entire list together whenever it fits. Extra-long lists
        // cycle only after exhausting the smaller, still legible text sizes.
        for size in [18.0, 15.0, 12.0] {
            let body = Lettering::new(font, (size * sc).max(9.0));
            let gutter = body.width(&format!("{}.", entries.len())) + body.height * 0.6;
            let width = column_w - gutter - 2.0 * body.height;
            let mut lines = Vec::new();
            for (i, entry) in entries.iter().enumerate() {
                for (j, line) in body.wrap(entry, width).into_iter().enumerate() {
                    lines.push((if j == 0 { i + 1 } else { 0 }, line));
                }
            }
            let step = body.height * 1.35;
            let page_size = ((h - 3.0 * body.height) / step).floor().max(1.0) as usize;
            if lines.len() <= page_size || size == 12.0 {
                return Some(Self {
                    body,
                    title,
                    lines,
                    column_w,
                    gutter,
                    step,
                    page_size,
                });
            }
        }
        None
    }

    fn page(&self, tick: u64) -> usize {
        // The live host keeps ticking while the city map is open (16 ms).
        ((tick / 500) % self.lines.len().div_ceil(self.page_size).max(1) as u64) as usize
    }
}

/// Reserve space *before* fitting the map texture. Its markers must all
/// continue to use exactly the same destination rectangle as the texture.
pub(super) fn draw_map_list(
    canvas: &mut Canvas<'_>,
    hud: &LiveHudTelemetry,
    font: Option<&MafiaBitmapFont>,
    [x, y, w, h]: [f32; 4],
) -> f32 {
    let sc = race::scale(canvas.width as f32, canvas.height as f32);
    let Some(list) = MapList::layout(hud, font, w, h, sc) else {
        return w;
    };
    let left = x + w - list.column_w;
    let body = list.body;
    let pad = body.height;
    canvas.fill_rect(left, y, list.column_w, h, COL_PANEL_RECESS);
    canvas.fill_rect(left, y, sc.max(1.0), h, COL_BRASS_OUTER);
    let tx = left + pad;
    let ty = y + pad * 0.65;
    let right = x + w - pad;
    body.draw(canvas, tx, ty, &list.title, COL_BRASS_HIGHLIGHT);
    let page = list.page(hud.fps_or_tick);
    let pages = list.lines.len().div_ceil(list.page_size);
    if pages > 1 {
        let label = format!("{}/{}", page + 1, pages);
        let px = right - body.width(&label);
        if px > tx + body.width(&list.title) + sc {
            body.draw(canvas, px, ty, &label, COL_CREAM_MUTED);
        }
    }
    canvas.fill_rect(tx, y + pad * 2.1, right - tx, sc.max(1.0), COL_BRASS_SHADOW);
    let start = page * list.page_size;
    for (i, (number, line)) in list.lines[start..].iter().take(list.page_size).enumerate() {
        let ty = y + 2.65 * pad + i as f32 * list.step;
        if *number != 0 {
            body.draw(canvas, tx, ty, &format!("{number}."), COL_BRASS_HIGHLIGHT);
        }
        body.draw(canvas, tx + list.gutter, ty, line, COL_IVORY_BRIGHT);
    }
    w - list.column_w - 12.0 * sc
}

/// Local contacts disappear beyond radar range. A destination still conveys
/// bearing, without pretending its world position lies on the radar rim.
pub(super) fn draw_compass(
    layout: &HudLayout,
    hud: &LiveHudTelemetry,
    mut segment: impl FnMut([f32; 2], [f32; 2], f32, [u8; 4]),
) {
    let center = Vec2::new(layout.radar_cx, layout.radar_cy);
    let sc = layout.scale;
    for blip in &hud.traffic_blips {
        if blip.kind != RadarBlipKind::Objective {
            continue;
        }
        let dx = blip.world_xz[0] - hud.player_pos[0];
        let dz = blip.world_xz[1] - hud.player_pos[2];
        let distance = dx.hypot(dz);
        if !distance.is_finite()
            || distance <= RADAR_WORLD_RANGE_METERS
            || !hud.player_yaw_rad.is_finite()
        {
            continue;
        }
        let dir = radar_vector(dx / distance, dz / distance, hud.player_yaw_rad);
        let tip = center + dir * (layout.radar_inner_r - 2.5 * sc);
        let back = tip - dir * (8.0 * sc);
        let wing = dir.perp() * (5.0 * sc);
        for (color, radius) in [(COL_PANEL_RECESS, 2.4), (COL_RADAR_OBJECTIVE_GOLD, 1.4)] {
            for end in [back + wing, back - wing] {
                segment(tip.to_array(), end.to_array(), radius * sc, color);
            }
        }
    }
}
