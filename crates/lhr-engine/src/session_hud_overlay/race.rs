//! Presentation only. Race order, clocks, targets and fire lifetime come from the session.
#![forbid(unsafe_code)]

use super::*;
use crate::racing_championship::{CHAMPIONSHIP_COMPETITOR_COUNT, CHAMPIONSHIP_ROUND_COUNT};
use glam::Vec2;

#[cfg(test)]
mod tests;

/// Keep story dialogue and messages visible. The existing objective card
/// has three lines and appends the gate distance to the final one.
pub(super) fn race_objective(
    state: &crate::mission_load_session::GameplaySessionState,
) -> Option<String> {
    let race = &state.autodrom_race;
    let Some((lap_ms, best_ms)) = state.script_race_clock() else {
        return race.objective_text();
    };
    let laps = state.race_total_laps();
    let count = state.race_competitor_count();
    let total = format_championship_lap_ms(Some(race.race_elapsed_ms));
    let lap = race.current_lap.min(laps);
    let place = race.position;
    Some(if race.finished {
        let best = format_championship_lap_ms(best_ms);
        format!("Cíl {lap}/{laps} | Pozice {place}/{count}\nCelkem {total}\nNej. kolo {best}")
    } else {
        let clock = format_championship_lap_ms(Some(lap_ms));
        format!("Kolo {lap}/{laps} | Pozice {place}/{count}\nČas kola {clock}\nCelkem {total}")
    })
}

// Keep at least 560 x 350 logical pixels for compact instruments. A 16:9 screen
// uses the same proportions from 720p through 4K. Tall windows scale by width.
pub(super) fn scale(w: f32, h: f32) -> f32 {
    (w / 1024.0)
        .min(h / 720.0)
        .clamp(0.9, 3.0)
        .min(w / 560.0)
        .min(h / 350.0)
}

pub(super) fn strip_bottom(layout: &HudLayout) -> f32 {
    80.0 * layout.scale
}

#[derive(Clone, Copy, Debug)]
struct Band {
    x: f32,
    y: f32,
    w: f32,
    sc: f32,
}

impl Band {
    fn strip(width: f32, layout: &HudLayout) -> Self {
        let sc = layout.scale;
        let left = layout.radar_cx + layout.radar_outer_r + 12.0 * sc;
        let w = (638.0 * sc).min(width - left - 16.0 * sc);
        Self {
            x: ((width - w) * 0.5).max(left),
            y: 16.0 * sc,
            w,
            sc,
        }
    }

    fn notice(
        self,
        canvas: &mut Canvas<'_>,
        font: Option<&MafiaBitmapFont>,
        text: &str,
        urgent: bool,
    ) {
        let sc = self.sc;
        let h = 34.0 * sc;
        let line_h = if urgent { 19.0 } else { 17.0 } * sc;
        let label = clean_hud_localized_text(text).replace('\n', " ");
        if label.is_empty() || self.w <= 0.0 || self.y + h > canvas.height as f32 {
            return;
        }
        let text_w = measure_hud_text(&label, font, line_h, (line_h / 8.0) as i32);
        let w = (text_w + 42.0 * sc).max(130.0 * sc).min(self.w);
        let x = self.x + (self.w - w) * 0.5;
        let bg = if urgent {
            [140, 21, 15, 250]
        } else {
            COL_TOAST_MAHOGANY
        };
        canvas.fill_rect(x, self.y, w, h, bg);
        canvas.stroke_rect(x, self.y, w, h, 1.3 * sc, COL_BRASS_HIGHLIGHT);
        centered(
            canvas,
            font,
            &label,
            x + w * 0.5,
            self.y + h * 0.5,
            w - 16.0 * sc,
            line_h,
            COL_IVORY_BRIGHT,
        );
    }
}

/// Fit actual glyph advances. The built-in 5x7 fallback only supports integer scales.
fn centered(
    canvas: &mut Canvas<'_>,
    font: Option<&MafiaBitmapFont>,
    text: &str,
    cx: f32,
    cy: f32,
    width: f32,
    height: f32,
    color: [u8; 4],
) {
    if height < 5.0 || width < 5.0 || text.is_empty() {
        return;
    }
    let mut px = (height / 8.0).floor().max(1.0) as i32;
    let mut h = height;
    let mut label = std::borrow::Cow::Borrowed(text);
    if let Some(font) = font {
        let measured = font.measure_width_px(text, h);
        if measured > width {
            h *= width / measured;
        }
    } else {
        while px > 1 && text_width_px(text, px) as f32 > width {
            px -= 1;
        }
        if text_width_px(text, px) as f32 > width {
            label = std::borrow::Cow::Owned(truncate_with_ellipsis(
                text,
                ((width + 1.0) / 6.0) as usize,
            ));
        }
        h = (7 * px) as f32;
    }
    let w = measure_hud_text(&label, font, h, px);
    canvas.draw_hud_text(
        (cx - w * 0.5).round(),
        (cy - h * 0.5).round(),
        &label,
        font,
        h,
        px,
        color,
        true,
    );
}

fn gate_direction(telemetry: &LiveHudTelemetry) -> Option<Vec2> {
    let target = telemetry
        .traffic_blips
        .iter()
        .find(|b| b.kind == RadarBlipKind::Objective)?;
    let [x, _, z] = telemetry.player_pos;
    let delta = Vec2::from_array(target.world_xz) - Vec2::new(x, z);
    let (sin, cos) = telemetry.player_yaw_rad.sin_cos();
    // HUD +Y is down. Project onto the car's right and negative forward axes.
    Vec2::new(
        delta.x * cos - delta.y * sin,
        -delta.x * sin - delta.y * cos,
    )
    .try_normalize()
}

pub(super) fn draw_strip(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    champ: &ChampionshipHudOverlay,
    assets: Option<&MafiaHudAssets>,
) {
    let band = Band::strip(canvas.width as f32, layout);
    let Band { x, y, w, sc } = band;
    let h = strip_bottom(layout) - y;
    let font = hud_font(assets);
    canvas.fill_rect(x + 2.0 * sc, y + 3.0 * sc, w, h, COL_SHADOW);
    canvas.fill_rect(x, y, w, h, [20, 17, 14, 237]);
    canvas.stroke_rect(x, y, w, h, 1.6 * sc, COL_BRASS_HIGHLIGHT);

    if let Some(p) = champ.progress {
        // Never shrink the four primary instruments to squeeze in secondary times.
        let wide = w >= 600.0 * sc;
        let show_round = w >= 480.0 * sc;
        let base = if wide {
            638.0
        } else if show_round {
            508.0
        } else {
            426.0
        };
        let mut left = x;
        let mut field = |name: &str, value: &str, units: f32, arrow: Option<Vec2>| {
            let field_w = units * w / base;
            if left > x {
                canvas.fill_rect(left, y + 9.0 * sc, sc, h - 18.0 * sc, COL_BRASS_SHADOW);
            }
            let mut cx = left + field_w * 0.5;
            let mut text_w = field_w - 12.0 * sc;
            if let Some(dir) = arrow {
                let center = Vec2::new(left + field_w - 22.0 * sc, y + h * 0.5);
                canvas.fill_circle_aa(center.x, center.y, 15.0 * sc, COL_MISSION_BANNER_BG);
                chevron(canvas, center, dir, 10.0 * sc, COL_RADAR_OBJECTIVE_GOLD);
                cx -= 17.0 * sc;
                text_w -= 34.0 * sc;
            }
            centered(
                canvas,
                font,
                name,
                cx,
                y + 17.0 * sc,
                text_w,
                14.0 * sc,
                COL_BRASS_HIGHLIGHT,
            );
            centered(
                canvas,
                font,
                value,
                cx,
                y + 41.0 * sc,
                text_w,
                24.0 * sc,
                COL_IVORY_BRIGHT,
            );
            left += field_w;
        };
        if show_round {
            field(
                "ZÁVOD",
                &format!("{}/{CHAMPIONSHIP_ROUND_COUNT}", p.round),
                82.0,
                None,
            );
        }
        field("KOLO", &format!("{}/{}", p.lap, p.laps), 76.0, None);
        field(
            "POZICE",
            &format!("{}/{CHAMPIONSHIP_COMPETITOR_COUNT}", p.position),
            84.0,
            None,
        );
        field(
            "ČAS KOLA",
            &format_championship_lap_ms(Some(p.lap_ms)),
            130.0,
            None,
        );
        if wide {
            field("NEJ. KOLO", &champ.best_lap_label, 130.0, None);
        }
        let distance = telemetry
            .objective_distance_m
            .filter(|d| d.is_finite() && *d >= 0.0)
            .map_or_else(|| "—".to_string(), |d| format!("{d:.0} m"));
        field("BRÁNA", &distance, 136.0, gate_direction(telemetry));
    } else {
        // A caller providing only the original formatted labels has no live clock.
        centered(
            canvas,
            font,
            &champ.phase_label,
            x + w * 0.5,
            y + 20.0 * sc,
            w - 24.0 * sc,
            21.0 * sc,
            COL_IVORY_BRIGHT,
        );
        centered(
            canvas,
            font,
            &champ.round_label,
            x + w * 0.5,
            y + 44.0 * sc,
            w - 24.0 * sc,
            15.0 * sc,
            COL_BRASS_HIGHLIGHT,
        );
    }

    let mut message = Band {
        y: strip_bottom(layout) + 8.0 * sc,
        ..band
    };
    if let Some(ms) = telemetry.vehicle_fire_warning_ms {
        message.notice(canvas, font, &fire_label(ms), true);
        return;
    }
    let banner = telemetry
        .mission_banner
        .as_deref()
        .map(clean_hud_localized_text)
        .unwrap_or_default();
    if !banner.is_empty() {
        message.notice(canvas, font, &banner, false);
        message.y += 40.0 * sc;
    }
    if let Some(toast) = &telemetry.status_toast {
        if clean_hud_localized_text(toast).to_lowercase() != banner.to_lowercase() {
            message.notice(canvas, font, toast, false);
        }
    }
}

fn fire_label(ms: u32) -> String {
    format!("VŮZ HOŘÍ!  VYSTUP!  {} s", ms.div_ceil(1000))
}

fn warning_band(
    width: u32,
    height: u32,
    layout: &HudLayout,
    tel: &LiveHudTelemetry,
    font: Option<&MafiaBitmapFont>,
) -> Band {
    let (w, h) = (width as f32, height as f32);
    let sc = scale(w, h);
    let gap = 8.0 * sc;
    let mut y = mission_banner_geometry(width, height, layout, tel)
        .map(|g| g.y + g.h)
        .or_else(|| chapter_banner_geometry(width, height, layout, tel).map(|g| g.y + g.h))
        .or_else(|| top_center_status_bottom(width, height, layout, tel))
        .map_or(16.0 * sc, |bottom| bottom + gap);
    let radar_bottom = layout.radar_cy + layout.radar_outer_r;
    let objective = objectives::card_geometry(width, height, layout, tel, font);
    let mut left = layout.radar_cx + layout.radar_outer_r + gap;
    let mut right = objective.as_ref().map_or(w - gap, |g| g.x - gap);
    if right - left < 320.0 * sc {
        y = y
            .max(radar_bottom + gap)
            .max(objective.map_or(0.0, |g| g.y + g.h + gap));
        left = gap;
        right = w - gap;
    }
    let width = (right - left).min(410.0 * sc);
    let x = ((w - width) * 0.5).min(right - width).max(left);
    Band { x, y, w: width, sc }
}

pub(super) fn draw_fire_warning(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    ms: u32,
    assets: Option<&MafiaHudAssets>,
) {
    let font = hud_font(assets);
    let band = warning_band(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        font,
    );
    band.notice(canvas, font, &fire_label(ms), true);
}

fn chevron(canvas: &mut Canvas<'_>, center: Vec2, dir: Vec2, r: f32, color: [u8; 4]) {
    let tip = center + dir * r;
    let back = center - dir * (r * 0.65);
    let side = dir.perp() * (r * 0.75);
    for (ink, radius) in [(COL_PANEL_RECESS, r * 0.38), (color, r * 0.22)] {
        for end in [back + side, back - side] {
            canvas.draw_tapered_segment_aa(
                tip.to_array(),
                end.to_array(),
                radius,
                radius,
                ink,
                None,
            );
        }
    }
}

/// Fixed north-up projection shared by the centerline, gate, rivals and player.
/// The radius uses every sample, preserving aspect even on an asymmetric track.
struct Circuit {
    origin: Vec2,
    center: Vec2,
    radius: f32,
    pixels_per_meter: f32,
}

impl Circuit {
    fn fit(points: &[[f32; 2]], center: Vec2, radius: f32) -> Option<Self> {
        if points.len() < 3 || radius <= 0.0 {
            return None;
        }
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = Vec2::splat(f32::NEG_INFINITY);
        for &point in points {
            let p = Vec2::from_array(point);
            if !p.is_finite() {
                return None;
            }
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let origin = (lo + hi) * 0.5;
        let extent = points
            .iter()
            .map(|&p| origin.distance_squared(Vec2::from_array(p)))
            .fold(0.0, f32::max)
            .sqrt();
        if !extent.is_finite() || extent < 0.001 {
            return None;
        }
        Some(Self {
            origin,
            center,
            radius,
            pixels_per_meter: radius / extent,
        })
    }

    fn project(&self, point: [f32; 2]) -> Vec2 {
        let offset = (Vec2::from_array(point) - self.origin) * self.pixels_per_meter;
        self.center + Vec2::new(offset.x, -offset.y)
    }

    // At grid spacing several racers may project to one pixel. Keep the
    // player's exact position, then give nearby contacts the closest free
    // callout on the disc. A leader always points back to the real contact.
    fn marker_position(
        &self,
        anchor: Vec2,
        player: Option<Vec2>,
        placed: &[(RadarBlipKind, Vec2)],
        sc: f32,
    ) -> Vec2 {
        let fits = |p: Vec2| {
            p.distance(self.center) <= self.radius + 3.0 * sc
                && player.is_none_or(|q| p.distance(q) >= 14.0 * sc)
                && placed.iter().all(|(_, q)| p.distance(*q) >= 11.0 * sc)
        };
        if fits(anchor) {
            return anchor;
        }
        // A whole staggered grid can collapse to one dot near the rim.
        // Increase angular resolution as the search moves farther out.
        for (radius, steps) in [
            (11., 8),
            (15., 8),
            (22., 12),
            (29., 16),
            (36., 20),
            (43., 24),
            (50., 28),
            (57., 32),
        ] {
            for i in 0..steps {
                let (s, c) = (TAU * i as f32 / steps as f32).sin_cos();
                let p = anchor + Vec2::new(s, -c) * (radius * sc);
                if fits(p) {
                    return p;
                }
            }
        }
        anchor
    }
}

pub(super) fn draw_map(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    expanded: bool,
) -> bool {
    let Some(points) = &telemetry.race_route else {
        return false;
    };
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let (cx, cy, r) = if expanded {
        (w * 0.5, h * 0.5, w.min(h) * 0.42)
    } else {
        (layout.radar_cx, layout.radar_cy, layout.radar_outer_r)
    };
    let sc = if expanded {
        scale(w, h) * 1.6
    } else {
        r / 76.0
    };
    let center = Vec2::new(cx, cy);
    let Some(map) = Circuit::fit(points, center, r - 15.0 * sc) else {
        return false;
    };
    if expanded {
        canvas.fill_rect(0.0, 0.0, w, h, COL_MODAL_SCRIM);
    }
    canvas.fill_circle_aa(cx + sc, cy + 2.0 * sc, r + sc, COL_SHADOW);
    canvas.fill_circle_aa(cx, cy, r, [14, 23, 21, 232]);
    canvas.stroke_ring_aa(cx, cy, r - 4.0 * sc, r, COL_BRASS_SHADOW);
    canvas.stroke_ring_aa(cx, cy, r - 2.6 * sc, r - sc, COL_BRASS_HIGHLIGHT);
    canvas.stroke_ring_aa(cx, cy, r - 6.0 * sc, r - 5.2 * sc, COL_BRASS_OUTER);

    for (radius, color) in [(2.8 * sc, COL_PANEL_RECESS), (1.55 * sc, COL_IVORY)] {
        let mut prev = map.project(points[points.len() - 1]);
        for &point in points {
            let pos = map.project(point);
            canvas.draw_tapered_segment_aa(
                prev.to_array(),
                pos.to_array(),
                radius,
                radius,
                color,
                None,
            );
            prev = pos;
        }
    }
    let [x, _, z] = telemetry.player_pos;
    let offset = map.project([x, z]) - center;
    let player = (offset.is_finite() && telemetry.player_yaw_rad.is_finite())
        .then(|| center + offset.clamp_length_max(map.radius));
    let mut placed = Vec::with_capacity(telemetry.traffic_blips.len());
    for kind in [RadarBlipKind::Objective, RadarBlipKind::Pursuer] {
        for blip in telemetry.traffic_blips.iter().filter(|b| b.kind == kind) {
            let anchor = map.project(blip.world_xz);
            if !anchor.is_finite() || anchor.distance(center) > map.radius + 3.0 * sc {
                continue;
            }
            let p = map.marker_position(anchor, player, &placed, sc);
            if p != anchor {
                canvas.draw_tapered_segment_aa(
                    anchor.to_array(),
                    p.to_array(),
                    0.6 * sc,
                    0.9 * sc,
                    COL_CREAM_MUTED,
                    None,
                );
            }
            placed.push((kind, p));
        }
    }
    for (kind, p) in placed {
        if kind == RadarBlipKind::Objective {
            for (size, color) in [(7.0, COL_PANEL_RECESS), (5.5, COL_RADAR_OBJECTIVE_GOLD)] {
                canvas.fill_diamond_clipped_aa(p.x, p.y, size * sc, color, cx, cy, r);
            }
        } else {
            canvas.fill_circle_aa(p.x, p.y, 4.3 * sc, COL_PANEL_RECESS);
            canvas.fill_circle_aa(p.x, p.y, 3.1 * sc, COL_RADAR_PURSUER_CRIMSON);
        }
    }
    if let Some(player) = player {
        let (sin, cos) = telemetry.player_yaw_rad.sin_cos();
        canvas.fill_circle_aa(player.x, player.y, 7.0 * sc, [17, 43, 48, 245]);
        chevron(
            canvas,
            player,
            Vec2::new(sin, -cos),
            6.6 * sc,
            COL_IVORY_BRIGHT,
        );
    }
    true
}

#[test]
fn all_mission_contacts_fit_at_the_radar_edge() {
    for angle in 0..32 {
        let (s, c) = (TAU * angle as f32 / 32.0).sin_cos();
        let map = Circuit {
            origin: Vec2::ZERO,
            center: Vec2::splat(92.0),
            radius: 61.0,
            pixels_per_meter: 1.0,
        };
        let anchor = map.center + Vec2::new(s, c) * map.radius;
        let mut placed = Vec::new();
        for i in 0..=crate::race_course::MAX_RIVALS {
            let p = map.marker_position(anchor, Some(anchor), &placed, 1.0);
            assert!(p.distance(anchor) >= 14.0 && p.distance(map.center) <= 64.0);
            assert!(placed.iter().all(|(_, prior)| p.distance(*prior) >= 11.0));
            let kind = if i == 0 {
                RadarBlipKind::Objective
            } else {
                RadarBlipKind::Pursuer
            };
            placed.push((kind, p));
        }
    }
}
