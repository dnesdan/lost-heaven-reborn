//! Fullscreen championship modal, pause menu, scene selector, Carcyclopedia plate, and scrolling credits overlays.
#![forbid(unsafe_code)]

use super::bitmap_font::{
    clean_hud_localized_text, hud_font, measure_hud_text, menu_font, text_width_px, title_font,
    truncate_hud_text, truncate_with_ellipsis, wrap_hud_lines,
};
use super::software_widgets::{
    sanitize_finite, Canvas, COL_BRASS_HIGHLIGHT, COL_BRASS_OUTER, COL_BRASS_SHADOW,
    COL_CREAM_MUTED, COL_CRIMSON, COL_IVORY, COL_IVORY_BRIGHT, COL_MODAL_ACTIVE_ROW, COL_MODAL_BG,
    COL_MODAL_HEADER_BG, COL_MODAL_ROW_ALT, COL_MODAL_SCRIM, COL_PANEL_RECESS, COL_PARCHMENT_BG,
    COL_PARCHMENT_BORDER_INNER, COL_PARCHMENT_BORDER_OUTER, COL_PARCHMENT_HEADER_BG,
    COL_PARCHMENT_INK, COL_PARCHMENT_MUTED_INK,
};
use super::telemetry::{
    CarcyclopediaHudCard, ChampionshipHudOverlay, CreditsOverlay, PauseMenuOverlay,
    SceneSelectorOverlay,
};
use crate::mafia_hud_assets::{blit_texture_region, MafiaHudAssets};
/// 1930s parchment/crimson **Velká cena Lost Heaven** championship modal
/// rendered during `PreRaceSetup`, `RoundStandings`, and `PodiumFinish`.
pub(super) fn draw_championship_modal_overlay(
    canvas: &mut Canvas<'_>,
    champ: &ChampionshipHudOverlay,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = (w / 800.0).min(h / 600.0).clamp(0.20, 3.6);
    let paper_tex = assets.and_then(|a| a.menu_paper.as_ref());

    // 1. Dark cinema scrim.
    canvas.fill_rect(0.0, 0.0, w, h, COL_MODAL_SCRIM);

    // 2. Centered 1930s parchment panel.
    let modal_w = (580.0 * sc).min((w * 0.90).max(20.0)).max(16.0);
    let modal_h = (420.0 * sc).min((h * 0.88).max(20.0)).max(16.0);
    let x = ((w - modal_w) * 0.5).clamp(0.0, (w - modal_w).max(0.0));
    let y = ((h - modal_h) * 0.5).clamp(0.0, (h - modal_h).max(0.0));
    let pad_x = (22.0 * sc).max(4.0);

    canvas.fill_rect(x + 6.0 * sc, y + 7.0 * sc, modal_w, modal_h, [0, 0, 0, 180]);
    canvas.fill_rect(x, y, modal_w, modal_h, COL_PARCHMENT_BG);
    if let Some(paper) = paper_tex {
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            paper,
            [0, 0, paper.width, paper.height],
            [
                x.round() as i32,
                y.round() as i32,
                modal_w.round().max(1.0) as i32,
                modal_h.round().max(1.0) as i32,
            ],
            false,
            0.94,
        );
    }

    // 3. Crimson Art Deco header bar.
    let header_h = (64.0 * sc).min(modal_h * 0.24).max(8.0);
    canvas.fill_rect(x, y, modal_w, header_h, COL_PARCHMENT_HEADER_BG);

    // Double sepia/brass Art Deco borders + corner squares.
    let outer_t = (2.4 * sc.clamp(0.65, 1.2)).max(1.0);
    canvas.stroke_rect(x, y, modal_w, modal_h, outer_t, COL_PARCHMENT_BORDER_OUTER);
    if modal_w > 18.0 && modal_h > 18.0 {
        let inset = outer_t + (3.2 * sc.clamp(0.65, 1.2)).max(1.5);
        canvas.stroke_rect(
            x + inset,
            y + inset,
            (modal_w - 2.0 * inset).max(1.0),
            (modal_h - 2.0 * inset).max(1.0),
            (1.2 * sc.clamp(0.65, 1.2)).max(0.8),
            COL_BRASS_OUTER,
        );
        let cs = (5.0 * sc.clamp(0.65, 1.2)).max(2.0);
        canvas.fill_rect(x + inset, y + inset, cs, cs, COL_BRASS_HIGHLIGHT);
        canvas.fill_rect(
            (x + modal_w - inset - cs).max(x),
            y + inset,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            x + inset,
            (y + modal_h - inset - cs).max(y),
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            (x + modal_w - inset - cs).max(x),
            (y + modal_h - inset - cs).max(y),
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
    }

    let footer_h = (34.0 * sc).min(modal_h * 0.16).max(6.0);
    let footer_y = (y + modal_h - footer_h).max(y + header_h);
    canvas.fill_rect(
        x + pad_x,
        footer_y,
        (modal_w - 2.0 * pad_x).max(1.0),
        (1.2 * sc).max(0.8),
        COL_PARCHMENT_BORDER_INNER,
    );

    if sc < 0.35 {
        return;
    }

    let t_font = title_font(assets);
    let m_font = menu_font(assets);
    let h_font = hud_font(assets);
    let inner_w = (modal_w - 2.0 * pad_x).max(12.0);
    let px = sc.floor().max(1.0) as i32;
    let fallback_h = (7 * px) as f32;
    let max_body_chars = ((inner_w / (6 * px) as f32).floor() as usize).max(12);

    // Header title + phase subtitle.
    let title = "VELKÁ CENA LOST HEAVEN";
    let title_h = (24.0 * sc).max(11.0);
    let title_scale = (2.0 * sc).round().max(1.0) as i32;
    let tw = measure_hud_text(title, t_font, title_h, title_scale);
    canvas.draw_hud_text(
        x + (modal_w - tw) * 0.5,
        y + (8.0 * sc).max(2.0),
        title,
        t_font,
        title_h,
        title_scale,
        COL_BRASS_HIGHLIGHT,
        true,
    );
    let sub_h = (14.0 * sc).max(8.5);
    let phase_clean = truncate_with_ellipsis(
        &clean_hud_localized_text(&champ.phase_label),
        max_body_chars,
    );
    let pw = measure_hud_text(&phase_clean, h_font, sub_h, px);
    canvas.draw_hud_text(
        x + (modal_w - pw) * 0.5,
        y + header_h - sub_h - (6.0 * sc).max(2.0),
        &phase_clean,
        h_font,
        sub_h,
        px,
        COL_IVORY_BRIGHT,
        true,
    );

    let mut cur_y = y + header_h + (12.0 * sc).max(3.0);

    // Optional gold/crimson trophy ribbon on PodiumFinish.
    if let Some(ref trophy_raw) = champ.trophy_banner {
        let trophy = truncate_with_ellipsis(&clean_hud_localized_text(trophy_raw), max_body_chars);
        if !trophy.is_empty() {
            let rib_h = (34.0 * sc)
                .min((footer_y - cur_y).max(8.0) * 0.30)
                .max(10.0);
            canvas.fill_rect(x + pad_x, cur_y, inner_w, rib_h, COL_CRIMSON);
            canvas.stroke_rect(
                x + pad_x,
                cur_y,
                inner_w,
                rib_h,
                (1.5 * sc).max(1.0),
                COL_BRASS_HIGHLIGHT,
            );
            let rib_text_h = (14.0 * sc).max(9.0);
            let rw = measure_hud_text(&trophy, m_font, rib_text_h, px);
            let glyph_h = if m_font.is_some() {
                rib_text_h
            } else {
                fallback_h
            };
            canvas.draw_hud_text(
                x + (modal_w - rw) * 0.5,
                cur_y + (rib_h - glyph_h) * 0.5,
                &trophy,
                m_font,
                rib_text_h,
                px,
                COL_BRASS_HIGHLIGHT,
                true,
            );
            cur_y += rib_h + (10.0 * sc).max(3.0);
        }
    }

    // Round / Car / Difficulty info strip.
    let info_h = (58.0 * sc)
        .min((footer_y - cur_y).max(12.0) * 0.42)
        .max(12.0);
    canvas.fill_rect(x + pad_x, cur_y, inner_w, info_h, [206, 184, 146, 210]);
    canvas.stroke_rect(
        x + pad_x,
        cur_y,
        inner_w,
        info_h,
        (1.0 * sc).max(0.8),
        COL_PARCHMENT_BORDER_INNER,
    );
    let info_line_h = (14.0 * sc).max(8.5);
    let round_line = truncate_with_ellipsis(
        &clean_hud_localized_text(&champ.round_label),
        max_body_chars,
    );
    canvas.draw_hud_text(
        x + pad_x + (10.0 * sc).max(3.0),
        cur_y + (6.0 * sc).max(2.0),
        &round_line,
        m_font,
        info_line_h,
        px,
        [124, 18, 14, 255],
        false,
    );
    let setup_line_raw = format!(
        "VŮZ: < {} >   |   OBTÍŽNOST: < {} >",
        champ.car_label, champ.difficulty_label
    );
    let setup_line =
        truncate_with_ellipsis(&clean_hud_localized_text(&setup_line_raw), max_body_chars);
    canvas.draw_hud_text(
        x + pad_x + (10.0 * sc).max(3.0),
        cur_y + info_h * 0.52,
        &setup_line,
        h_font,
        (13.0 * sc).max(8.5),
        px,
        COL_PARCHMENT_INK,
        false,
    );
    cur_y += info_h + (10.0 * sc).max(3.0);

    // 4-driver standings / starting grid table.
    let avail_table_h = (footer_y - cur_y - (8.0 * sc).max(2.0)).max(0.0);
    if !champ.standings.is_empty() && avail_table_h >= 16.0 {
        let header_row_h = (20.0 * sc).min(avail_table_h * 0.28).max(8.0);
        canvas.fill_rect(x + pad_x, cur_y, inner_w, header_row_h, [92, 62, 34, 215]);
        let col_h = (12.0 * sc).max(8.0);
        let col_ty =
            cur_y + (header_row_h - if h_font.is_some() { col_h } else { fallback_h }) * 0.5;
        canvas.draw_hud_text(
            x + pad_x + (10.0 * sc).max(3.0),
            col_ty,
            "POŘ.  JEZDEC",
            h_font,
            col_h,
            px,
            COL_IVORY_BRIGHT,
            true,
        );
        let right_hdr = "BODY   NEJ. KOLO";
        let rhw = measure_hud_text(right_hdr, h_font, col_h, px);
        canvas.draw_hud_text(
            (x + pad_x + inner_w - rhw - (10.0 * sc).max(3.0)).max(x + pad_x),
            col_ty,
            right_hdr,
            h_font,
            col_h,
            px,
            COL_IVORY_BRIGHT,
            true,
        );
        cur_y += header_row_h + (2.0 * sc).max(1.0);

        let rows_to_show = champ.standings.len().min(4);
        let rem_h = (footer_y - cur_y - (6.0 * sc).max(2.0)).max(8.0);
        let row_h = (rem_h / rows_to_show as f32).clamp(10.0, (32.0 * sc).max(12.0));
        let row_font_h = (15.0 * sc).max(8.5);
        for (idx, (name, pts, best_lap)) in champ.standings.iter().take(rows_to_show).enumerate() {
            let ry = cur_y + idx as f32 * row_h;
            if ry + row_h > footer_y {
                break;
            }
            let is_tommy = name.to_ascii_lowercase().contains("tommy");
            let row_bg = if is_tommy {
                [144, 26, 20, 224]
            } else if idx % 2 == 0 {
                [214, 194, 158, 190]
            } else {
                [198, 176, 138, 185]
            };
            canvas.fill_rect(x + pad_x, ry, inner_w, (row_h - 2.0).max(4.0), row_bg);
            if is_tommy {
                canvas.stroke_rect(
                    x + pad_x,
                    ry,
                    inner_w,
                    (row_h - 2.0).max(4.0),
                    1.0,
                    COL_BRASS_HIGHLIGHT,
                );
            }
            let text_col = if is_tommy {
                COL_IVORY_BRIGHT
            } else {
                COL_PARCHMENT_INK
            };
            let glyph_h = if h_font.is_some() {
                row_font_h
            } else {
                fallback_h
            };
            let rty = ry + ((row_h - 2.0).max(4.0) - glyph_h) * 0.5;
            let left_txt = truncate_with_ellipsis(
                &format!("{}.  {}", idx + 1, clean_hud_localized_text(name)),
                (max_body_chars * 2 / 3).max(8),
            );
            canvas.draw_hud_text(
                x + pad_x + (10.0 * sc).max(3.0),
                rty,
                &left_txt,
                h_font,
                row_font_h,
                px,
                text_col,
                is_tommy,
            );
            let right_txt = format!("{pts:>2} b.   {best_lap}");
            let rtw = measure_hud_text(&right_txt, h_font, row_font_h, px);
            canvas.draw_hud_text(
                (x + pad_x + inner_w - rtw - (10.0 * sc).max(3.0)).max(x + pad_x),
                rty,
                &right_txt,
                h_font,
                row_font_h,
                px,
                text_col,
                is_tommy,
            );
        }
    }

    // Footer control hint.
    let footer_clean = truncate_with_ellipsis(
        &clean_hud_localized_text(&champ.footer_hint),
        max_body_chars,
    );
    if !footer_clean.is_empty() {
        let fh = (13.0 * sc).max(8.0);
        let fw = measure_hud_text(&footer_clean, h_font, fh, px);
        let glyph_h = if h_font.is_some() { fh } else { fallback_h };
        canvas.draw_hud_text(
            x + (modal_w - fw) * 0.5,
            footer_y + (footer_h - glyph_h) * 0.5,
            &footer_clean,
            h_font,
            fh,
            px,
            COL_PARCHMENT_MUTED_INK,
            false,
        );
    }
}

pub(super) const MAX_VISIBLE_MODAL_ITEMS: usize = 10;

#[derive(Clone, Debug)]
pub(super) struct ModalMenuGeometry {
    pub(super) scale: f32,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) header_h: f32,
    pub(super) footer_h: f32,
    pub(super) list_y: f32,
    pub(super) row_h: f32,
    pub(super) pad_x: f32,
    pub(super) title_scale: i32,
    pub(super) item_scale: i32,
    pub(super) selected: usize,
    pub(super) scroll_start: usize,
    pub(super) visible_rows: usize,
    pub(super) total_items: usize,
}

pub(super) fn modal_menu_geometry(
    width: u32,
    height: u32,
    title: &str,
    items: &[String],
    selected_index: usize,
    footer_hint: &str,
) -> ModalMenuGeometry {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let msc = (w / 640.0).min(h / 360.0).clamp(0.25, 1.35);

    let title_scale = if width >= 960 && height >= 540 { 2 } else { 1 };
    let item_scale = if width >= 1100 && height >= 620 && items.len() <= 6 {
        2
    } else {
        1
    };

    let pad_x = (20.0 * msc.clamp(0.6, 1.2)).max(4.0);
    let header_h = (if title_scale >= 2 { 44.0 } else { 26.0 } * msc.clamp(0.75, 1.15))
        .max(14.0)
        .min(h * 0.24);
    let footer_h = (26.0 * msc.clamp(0.75, 1.15)).max(12.0).min(h * 0.18);
    let list_pad_y = (10.0 * msc.clamp(0.6, 1.15)).max(3.0);
    let row_h = (if item_scale >= 2 { 30.0 } else { 20.0 } * msc.clamp(0.75, 1.15)).max(11.0);

    let max_panel_h = (h * 0.88).max(24.0);
    let avail_list_h = (max_panel_h - header_h - footer_h - 2.0 * list_pad_y).max(row_h);
    let max_rows_by_h = (avail_list_h / row_h).floor().max(1.0) as usize;
    let visible_rows = if items.is_empty() {
        0
    } else {
        items.len().min(MAX_VISIBLE_MODAL_ITEMS).min(max_rows_by_h)
    };

    let selected = if items.is_empty() {
        0
    } else {
        selected_index.min(items.len() - 1)
    };
    let scroll_start = if items.len() <= visible_rows || visible_rows == 0 {
        0
    } else {
        let half = visible_rows / 2;
        selected
            .saturating_sub(half)
            .min(items.len().saturating_sub(visible_rows))
    };

    let title_w = text_width_px(title, title_scale) as f32 + (48.0 * msc.clamp(0.6, 1.2));
    let footer_w = text_width_px(footer_hint, 1) as f32;
    let max_item_w = items
        .iter()
        .map(|it| text_width_px(it, item_scale) as f32 + (24.0 * item_scale as f32))
        .fold(0.0f32, f32::max);
    let desired_w = title_w.max(footer_w).max(max_item_w) + 2.0 * pad_x + 18.0;
    let max_panel_w = (w * 0.86).clamp(24.0, 760.0);
    let min_panel_w = (300.0 * msc.clamp(0.75, 1.2)).min(max_panel_w);
    let panel_w = desired_w.clamp(min_panel_w, max_panel_w);

    let list_block_h = if visible_rows == 0 {
        row_h
    } else {
        (visible_rows as f32) * row_h
    };
    let panel_h = (header_h + 2.0 * list_pad_y + list_block_h + footer_h).min(max_panel_h);
    let x = ((w - panel_w) * 0.5).clamp(0.0, (w - panel_w).max(0.0));
    let y = ((h - panel_h) * 0.5).clamp(0.0, (h - panel_h).max(0.0));
    let list_y = y + header_h + list_pad_y;

    ModalMenuGeometry {
        scale: msc,
        x,
        y,
        w: panel_w,
        h: panel_h,
        header_h,
        footer_h,
        list_y,
        row_h,
        pad_x,
        title_scale,
        item_scale,
        selected,
        scroll_start,
        visible_rows,
        total_items: items.len(),
    }
}

fn draw_modal_menu_overlay(
    canvas: &mut Canvas<'_>,
    title: &str,
    items: &[String],
    selected_index: usize,
    footer_hint: &str,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as u32;
    let h = canvas.height as u32;
    let geom = modal_menu_geometry(w, h, title, items, selected_index, footer_hint);
    let msc = geom.scale;
    let paper_tex = assets.and_then(|a| a.menu_paper.as_ref());
    let has_paper = paper_tex.is_some();

    // 1. Fullscreen semi-transparent dark charcoal backdrop scrim.
    canvas.fill_rect(0.0, 0.0, w as f32, h as f32, COL_MODAL_SCRIM);

    // 2. Centered panel drop shadow + authentic Mafia 1 `papir3.tga` parchment
    //    artwork (when loaded) or dark charcoal Art Deco backing.
    canvas.fill_rect(
        geom.x + 5.0 * msc,
        geom.y + 6.0 * msc,
        geom.w,
        geom.h,
        [0, 0, 0, 170],
    );
    if let Some(paper) = paper_tex {
        canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, [218, 198, 162, 244]);
        blit_texture_region(
            canvas.rgba,
            w,
            h,
            paper,
            [0, 0, paper.width, paper.height],
            [
                geom.x.round() as i32,
                geom.y.round() as i32,
                geom.w.round().max(1.0) as i32,
                geom.h.round().max(1.0) as i32,
            ],
            false,
            0.96,
        );
        // Subtle warm parchment header wash so the crimson title stands out.
        canvas.fill_rect(geom.x, geom.y, geom.w, geom.header_h, [72, 22, 16, 48]);
    } else {
        canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_MODAL_BG);
        // 3. Crisp crimson-tinted header bar.
        canvas.fill_rect(geom.x, geom.y, geom.w, geom.header_h, COL_MODAL_HEADER_BG);
    }

    // 4. Double antique-gold / dark-sepia 1930s Art Deco border + corner accents.
    let outer_t = (2.2 * msc.clamp(0.7, 1.2)).max(1.0);
    let outer_border_col = if has_paper {
        [96, 66, 36, 245]
    } else {
        COL_BRASS_HIGHLIGHT
    };
    let inner_border_col = if has_paper {
        [136, 98, 54, 225]
    } else {
        COL_BRASS_OUTER
    };
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, outer_border_col);
    if geom.w > 18.0 && geom.h > 18.0 {
        let inset = outer_t + (3.0 * msc.clamp(0.7, 1.2)).max(1.5);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (1.1 * msc.clamp(0.7, 1.2)).max(0.8),
            inner_border_col,
        );
        // Subtle corner squares.
        let cs = (4.5 * msc.clamp(0.7, 1.2)).max(2.0);
        canvas.fill_rect(geom.x + inset, geom.y + inset, cs, cs, outer_border_col);
        canvas.fill_rect(
            geom.x + geom.w - inset - cs,
            geom.y + inset,
            cs,
            cs,
            outer_border_col,
        );
        canvas.fill_rect(
            geom.x + inset,
            geom.y + geom.h - inset - cs,
            cs,
            cs,
            outer_border_col,
        );
        canvas.fill_rect(
            geom.x + geom.w - inset - cs,
            geom.y + geom.h - inset - cs,
            cs,
            cs,
            outer_border_col,
        );
    }

    // Horizontal rule below header.
    let header_rule_y = geom.y + geom.header_h;
    canvas.fill_rect(
        geom.x + outer_t,
        header_rule_y,
        (geom.w - 2.0 * outer_t).max(1.0),
        (1.4 * msc.clamp(0.7, 1.2)).max(1.0),
        inner_border_col,
    );

    // Horizontal rule above footer.
    let footer_y = geom.y + geom.h - geom.footer_h;
    canvas.fill_rect(
        geom.x + geom.pad_x,
        footer_y,
        (geom.w - 2.0 * geom.pad_x).max(1.0),
        (1.0 * msc.clamp(0.7, 1.2)).max(0.8),
        COL_BRASS_SHADOW,
    );

    let scrollable = geom.total_items > geom.visible_rows && geom.visible_rows > 0;
    let scrollbar_reserve = if scrollable {
        (12.0 * msc).max(6.0)
    } else {
        0.0
    };

    let t_font = title_font(assets);
    let m_font = menu_font(assets);
    let title_h_px = if geom.title_scale >= 2 {
        (22.0 * msc.clamp(0.75, 1.2)).clamp(14.0, 28.0)
    } else {
        (15.0 * msc.clamp(0.75, 1.2)).clamp(10.0, 20.0)
    };
    let item_h_px = if geom.item_scale >= 2 {
        (18.0 * msc.clamp(0.75, 1.2)).clamp(12.0, 22.0)
    } else {
        (13.5 * msc.clamp(0.75, 1.2)).clamp(9.5, 16.0)
    };
    let footer_h_px = (11.5 * msc.clamp(0.75, 1.15)).clamp(8.5, 14.0);

    // 5. Header title text (+ scroll counter when scrollable).
    if msc >= 0.45 {
        let title_clean = clean_hud_localized_text(title);
        let max_title_chars =
            (((geom.w - 2.0 * geom.pad_x) / (6 * geom.title_scale) as f32).floor() as usize).max(4);
        let title_fit = truncate_hud_text(&title_clean, max_title_chars);
        let tw = measure_hud_text(&title_fit, t_font, title_h_px, geom.title_scale);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let glyph_h = if t_font.is_some() {
            title_h_px
        } else {
            (7 * geom.title_scale) as f32
        };
        let ty = geom.y + (geom.header_h - glyph_h) * 0.5;
        let title_col = if has_paper {
            [128, 18, 14, 255]
        } else {
            COL_BRASS_HIGHLIGHT
        };
        canvas.draw_hud_text(
            tx,
            ty,
            &title_fit,
            t_font,
            title_h_px,
            geom.title_scale,
            title_col,
            !has_paper,
        );

        if scrollable {
            let counter = format!("{}/{}", geom.selected + 1, geom.total_items);
            let cw = measure_hud_text(&counter, m_font, footer_h_px, 1);
            let cx = geom.x + geom.w - geom.pad_x - cw;
            let ch_h = if m_font.is_some() { footer_h_px } else { 7.0 };
            let cy = geom.y + (geom.header_h - ch_h) * 0.5;
            if cx > tx + tw + 6.0 {
                let cnt_col = if has_paper {
                    [72, 48, 28, 255]
                } else {
                    COL_CREAM_MUTED
                };
                canvas.draw_hud_text(
                    cx,
                    cy,
                    &counter,
                    m_font,
                    footer_h_px,
                    1,
                    cnt_col,
                    !has_paper,
                );
            }
        }
    }

    // 6. Menu rows (scrollable window up to 10 visible items).
    let row_x = geom.x + geom.pad_x;
    let row_w = (geom.w - 2.0 * geom.pad_x - scrollbar_reserve).max(8.0);
    let text_inset_x = (10.0 * msc.clamp(0.7, 1.2)).max(4.0);
    let max_row_chars =
        (((row_w - 2.0 * text_inset_x) / (6 * geom.item_scale) as f32).floor() as usize).max(4);

    for vis_idx in 0..geom.visible_rows {
        let item_idx = geom.scroll_start + vis_idx;
        let Some(item_raw) = items.get(item_idx) else {
            break;
        };
        let ry = geom.list_y + (vis_idx as f32) * geom.row_h;
        let is_selected = item_idx == geom.selected;

        if is_selected {
            canvas.fill_rect(
                row_x,
                ry + 1.0,
                row_w,
                (geom.row_h - 2.0).max(2.0),
                COL_MODAL_ACTIVE_ROW,
            );
            canvas.stroke_rect(
                row_x,
                ry + 1.0,
                row_w,
                (geom.row_h - 2.0).max(2.0),
                (1.2 * msc.clamp(0.7, 1.2)).max(1.0),
                COL_BRASS_HIGHLIGHT,
            );
            // Left gold highlight bar.
            canvas.fill_rect(
                row_x + 1.0,
                ry + 2.0,
                (3.5 * msc.clamp(0.7, 1.2)).max(2.0),
                (geom.row_h - 4.0).max(1.0),
                COL_BRASS_HIGHLIGHT,
            );
        } else if vis_idx % 2 == 0 {
            let alt_col = if has_paper {
                [84, 58, 32, 34]
            } else {
                COL_MODAL_ROW_ALT
            };
            canvas.fill_rect(row_x, ry + 1.0, row_w, (geom.row_h - 2.0).max(2.0), alt_col);
        }

        if msc >= 0.45 {
            let item_clean = clean_hud_localized_text(item_raw);
            let label = if is_selected {
                format!("> {item_clean}")
            } else {
                format!("  {item_clean}")
            };
            let fitted = truncate_hud_text(&label, max_row_chars);
            let tx = row_x + text_inset_x;
            let glyph_h = if m_font.is_some() {
                item_h_px
            } else {
                (7 * geom.item_scale) as f32
            };
            let ty = ry + (geom.row_h - glyph_h) * 0.5;
            let color = if is_selected {
                COL_IVORY_BRIGHT
            } else if has_paper {
                [36, 22, 14, 255]
            } else {
                COL_CREAM_MUTED
            };
            canvas.draw_hud_text(
                tx,
                ty,
                &fitted,
                m_font,
                item_h_px,
                geom.item_scale,
                color,
                is_selected || !has_paper,
            );
        }
    }

    // 7. Gold scrollbar indicator when items exceed visible window.
    if scrollable {
        let track_x = row_x + row_w + (4.0 * msc).max(2.0);
        let track_w = (4.5 * msc).max(2.0);
        let track_y = geom.list_y + 2.0;
        let track_h = ((geom.visible_rows as f32) * geom.row_h - 4.0).max(8.0);
        canvas.fill_rect(track_x, track_y, track_w, track_h, COL_PANEL_RECESS);
        canvas.stroke_rect(track_x, track_y, track_w, track_h, 0.8, COL_BRASS_SHADOW);

        let thumb_frac = (geom.visible_rows as f32 / geom.total_items as f32).clamp(0.12, 1.0);
        let thumb_h = (track_h * thumb_frac).max(6.0).min(track_h);
        let max_scroll = geom.total_items.saturating_sub(geom.visible_rows).max(1);
        let scroll_frac = (geom.scroll_start as f32 / max_scroll as f32).clamp(0.0, 1.0);
        let thumb_y = track_y + (track_h - thumb_h) * scroll_frac;
        canvas.fill_rect(track_x, thumb_y, track_w, thumb_h, COL_BRASS_HIGHLIGHT);
    }

    // 8. Centered footer hint.
    if msc >= 0.45 && !footer_hint.trim().is_empty() {
        let footer_clean = clean_hud_localized_text(footer_hint);
        let max_footer_chars = (((geom.w - 2.0 * geom.pad_x) / 6.0).floor() as usize).max(6);
        let footer_fit = truncate_hud_text(&footer_clean, max_footer_chars);
        let fw = measure_hud_text(&footer_fit, m_font, footer_h_px, 1);
        let fx = geom.x + (geom.w - fw) * 0.5;
        let glyph_h = if m_font.is_some() { footer_h_px } else { 7.0 };
        let fy = footer_y + (geom.footer_h - glyph_h) * 0.5;
        let footer_col = if has_paper {
            [68, 44, 24, 255]
        } else {
            COL_CREAM_MUTED
        };
        canvas.draw_hud_text(
            fx,
            fy,
            &footer_fit,
            m_font,
            footer_h_px,
            1,
            footer_col,
            !has_paper,
        );
    }
}

pub(super) fn draw_pause_menu_overlay(
    canvas: &mut Canvas<'_>,
    pause: &PauseMenuOverlay,
    assets: Option<&MafiaHudAssets>,
) {
    draw_modal_menu_overlay(
        canvas,
        &pause.title,
        &pause.items,
        pause.selected_index,
        &pause.footer_hint,
        assets,
    );
}

pub(super) fn draw_scene_selector_overlay(
    canvas: &mut Canvas<'_>,
    selector: &SceneSelectorOverlay,
    assets: Option<&MafiaHudAssets>,
) {
    draw_modal_menu_overlay(
        canvas,
        &selector.title,
        &selector.items,
        selector.selected_index,
        &selector.footer_hint,
        assets,
    );
}

#[derive(Clone, Copy, Debug)]
pub(super) struct CarcyclopediaPlateGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) header_h: f32,
    pub(super) footer_h: f32,
    pub(super) pad_x: f32,
    pub(super) scale: f32,
}

pub(super) fn carcyclopedia_plate_geometry(width: u32, height: u32) -> CarcyclopediaPlateGeometry {
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;
    let scale = (wf / 1280.0).min(hf / 720.0).clamp(0.2, 3.0);
    let margin_x = (24.0 * scale).min(wf * 0.08).max(0.0);
    let margin_y = (28.0 * scale).min(hf * 0.08).max(0.0);
    let max_w = (wf - 2.0 * margin_x).max(1.0);
    let w = (wf * 0.36).clamp(48.0_f32.min(max_w), max_w);
    let max_h = (hf - 2.0 * margin_y).max(1.0);
    let h = (hf * 0.78).clamp(40.0_f32.min(max_h), max_h);
    let x = (wf - margin_x - w).max(0.0);
    let y = ((hf - h) * 0.5).max(0.0);
    let header_h = (46.0 * scale).min(h * 0.25).max(1.0);
    let footer_h = (34.0 * scale).min(h * 0.20).max(1.0);
    let pad_x = (16.0 * scale).min(w * 0.12).max(1.0);
    CarcyclopediaPlateGeometry {
        x,
        y,
        w,
        h,
        header_h,
        footer_h,
        pad_x,
        scale,
    }
}

fn split_inline_carcyclopedia_segments(text: &str) -> Vec<String> {
    const INLINE_SPEC_MARKERS: &[&str] = &[
        "Hmotnost:",
        "Váha:",
        "Výkon:",
        "Výkon motoru:",
        "Max. rychlost:",
        "Max.rychlost:",
        "Maximální rychlost:",
        "Rychlost:",
        "Motor:",
        "Typ motoru:",
        "Zdvihový objem:",
        "Objem motoru:",
        "Objem:",
        "Obsah:",
        "Převodovka:",
        "Počet rychlostí:",
        "Počet válců:",
        "Pohon:",
        "Náhon:",
        "Weight:",
        "Power:",
        "Max. speed:",
        "Top speed:",
        "Engine:",
        "Gearbox:",
        "Transmission:",
    ];
    let mut out = Vec::new();
    for raw_seg in text.split(['\n', '~']) {
        let s = raw_seg.trim();
        if s.is_empty() {
            continue;
        }
        let mut cuts = Vec::new();
        for marker in INLINE_SPEC_MARKERS {
            let mut search_from = 0usize;
            while let Some(rel) = s[search_from..].find(marker) {
                let idx = search_from + rel;
                if idx > 0 {
                    cuts.push(idx);
                }
                search_from = idx + marker.len();
            }
        }
        if cuts.is_empty() {
            out.push(s.to_string());
        } else {
            cuts.sort_unstable();
            cuts.dedup();
            let mut prev = 0usize;
            for cut in cuts {
                let part = s[prev..cut].trim();
                if !part.is_empty() {
                    out.push(part.to_string());
                }
                prev = cut;
            }
            let tail = s[prev..].trim();
            if !tail.is_empty() {
                out.push(tail.to_string());
            }
        }
    }
    out
}

fn split_carcyclopedia_specs_and_narrative(
    lines: &[String],
) -> (Vec<(String, String)>, Vec<String>) {
    let mut specs = Vec::new();
    let mut narrative = Vec::new();
    for raw in lines {
        for seg in split_inline_carcyclopedia_segments(raw) {
            if let Some((label, val)) = seg.split_once(':') {
                let l = clean_hud_localized_text(label.trim());
                let v = clean_hud_localized_text(val.trim());
                if !l.is_empty() && !v.is_empty() && l.chars().count() <= 24 && specs.len() < 8 {
                    specs.push((l, v));
                    continue;
                }
            }
            narrative.push(seg);
        }
    }
    (specs, narrative)
}

/// Render the 1930s parchment Carcyclopedia Info Plate (`autosalon` / `GM_Carcyclopedia`).
pub(super) fn draw_carcyclopedia_info_plate(
    canvas: &mut Canvas<'_>,
    card: &CarcyclopediaHudCard,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as u32;
    let h = canvas.height as u32;
    let geom = carcyclopedia_plate_geometry(w, h);
    let sc = geom.scale;
    let paper_tex = assets.and_then(|a| a.menu_paper.as_ref());

    // 1. Subtle bottom-right drop shadow + 1930s parchment sheet (`papir3.tga` when loaded).
    canvas.fill_rect(
        geom.x + (5.0 * sc).max(1.0),
        geom.y + (6.0 * sc).max(1.0),
        geom.w,
        geom.h,
        [0, 0, 0, 155],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_PARCHMENT_BG);
    if let Some(paper) = paper_tex {
        blit_texture_region(
            canvas.rgba,
            w,
            h,
            paper,
            [0, 0, paper.width, paper.height],
            [
                geom.x.round() as i32,
                geom.y.round() as i32,
                geom.w.round().max(1.0) as i32,
                geom.h.round().max(1.0) as i32,
            ],
            false,
            0.94,
        );
    }

    // 2. Crimson/sepia header band ("ENCYKLOPEDIE AUT").
    canvas.fill_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.header_h,
        COL_PARCHMENT_HEADER_BG,
    );

    // 3. Double 1930s Art Deco border + corner accents.
    let outer_t = (2.2 * sc.clamp(0.6, 1.3)).max(1.0);
    canvas.stroke_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        outer_t,
        COL_PARCHMENT_BORDER_OUTER,
    );
    if geom.w > 18.0 && geom.h > 18.0 {
        let inset = outer_t + (3.0 * sc.clamp(0.6, 1.2)).max(1.5);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (1.1 * sc.clamp(0.6, 1.2)).max(0.8),
            COL_PARCHMENT_BORDER_INNER,
        );
        let cs = (4.5 * sc.clamp(0.6, 1.2)).max(2.0);
        canvas.fill_rect(geom.x + inset, geom.y + inset, cs, cs, COL_BRASS_HIGHLIGHT);
        canvas.fill_rect(
            geom.x + geom.w - inset - cs,
            geom.y + inset,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            geom.x + inset,
            geom.y + geom.h - inset - cs,
            cs,
            cs,
            COL_PARCHMENT_BORDER_OUTER,
        );
        canvas.fill_rect(
            geom.x + geom.w - inset - cs,
            geom.y + geom.h - inset - cs,
            cs,
            cs,
            COL_PARCHMENT_BORDER_OUTER,
        );
    }

    // Horizontal divider rules.
    let header_rule_y = geom.y + geom.header_h;
    canvas.fill_rect(
        geom.x + outer_t,
        header_rule_y,
        (geom.w - 2.0 * outer_t).max(1.0),
        (1.6 * sc.clamp(0.6, 1.2)).max(1.0),
        COL_BRASS_HIGHLIGHT,
    );
    let footer_y = geom.y + geom.h - geom.footer_h;
    canvas.fill_rect(
        geom.x + geom.pad_x,
        footer_y,
        (geom.w - 2.0 * geom.pad_x).max(1.0),
        (1.0 * sc.clamp(0.6, 1.2)).max(0.8),
        COL_PARCHMENT_BORDER_INNER,
    );

    if sc < 0.35 || geom.w < 96.0 || geom.h < 80.0 {
        return;
    }

    let t_font = title_font(assets);
    let m_font = menu_font(assets);
    let header_scale: i32 = if sc >= 0.85 { 2 } else { 1 };
    let header_px = (20.0 * sc.clamp(0.7, 1.2)).clamp(12.0, 26.0);
    let name_scale: i32 = if sc >= 0.75 { 2 } else { 1 };
    let name_px = (21.0 * sc.clamp(0.7, 1.2)).clamp(13.0, 26.0);
    let body_px = (14.0 * sc.clamp(0.7, 1.15)).clamp(10.0, 18.0);
    let footer_px = (11.5 * sc.clamp(0.7, 1.15)).clamp(9.0, 14.0);
    let inner_w = (geom.w - 2.0 * geom.pad_x).max(16.0);
    let content_x = geom.x + geom.pad_x;

    // 4. Header text: "ENCYKLOPEDIE AUT" + right-aligned index ("1 / 83").
    let header_title = "ENCYKLOPEDIE AUT";
    let hdr_h = if t_font.is_some() {
        header_px
    } else {
        (7 * header_scale) as f32
    };
    let hdr_y = geom.y + (geom.header_h - hdr_h) * 0.5;
    canvas.draw_hud_text(
        content_x,
        hdr_y,
        header_title,
        t_font,
        header_px,
        header_scale,
        COL_BRASS_HIGHLIGHT,
        true,
    );

    let index_clean = clean_hud_localized_text(&card.index_label);
    if !index_clean.is_empty() {
        let idx_w = measure_hud_text(&index_clean, m_font, body_px, 1);
        let idx_x = (geom.x + geom.w - geom.pad_x - idx_w).max(content_x);
        let idx_h = if m_font.is_some() { body_px } else { 7.0 };
        let idx_y = geom.y + (geom.header_h - idx_h) * 0.5;
        canvas.draw_hud_text(
            idx_x,
            idx_y,
            &index_clean,
            m_font,
            body_px,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }

    // 5. Car Name (prominent crimson ink) + Manufacturer/Class + Color count & Turntable pill.
    let mut cursor_y = header_rule_y + (14.0 * sc).max(6.0);
    let max_name_chars = ((inner_w / (6 * name_scale) as f32).floor() as usize).max(8);
    let car_name_fit = truncate_hud_text(&clean_hud_localized_text(&card.car_name), max_name_chars);
    let name_h = if t_font.is_some() {
        name_px
    } else {
        (7 * name_scale) as f32
    };
    canvas.draw_hud_text(
        content_x,
        cursor_y,
        &car_name_fit,
        t_font,
        name_px,
        name_scale,
        [136, 20, 16, 255],
        false,
    );
    cursor_y += name_h + (8.0 * sc).max(4.0);

    let max_body_chars = ((inner_w
        / (if m_font.is_some() {
            body_px * 0.52
        } else {
            6.0
        }))
    .floor() as usize)
        .max(12);
    let mfg_clean = clean_hud_localized_text(&card.manufacturer_class);
    if !mfg_clean.is_empty() {
        let mfg_fit = truncate_hud_text(&mfg_clean, max_body_chars);
        let mfg_h = if m_font.is_some() { body_px } else { 7.0 };
        canvas.draw_hud_text(
            content_x,
            cursor_y,
            &mfg_fit,
            m_font,
            body_px,
            1,
            COL_PARCHMENT_MUTED_INK,
            false,
        );
        cursor_y += mfg_h + (6.0 * sc).max(3.0);
    }

    let meta_line = format!(
        "Barvy: {}   |   Otáčení: {}",
        card.color_count.max(1),
        if card.auto_rotate { "ZAP" } else { "VYP" }
    );
    let meta_fit = truncate_hud_text(&meta_line, max_body_chars);
    let meta_h = if m_font.is_some() { body_px } else { 7.0 };
    canvas.draw_hud_text(
        content_x,
        cursor_y,
        &meta_fit,
        m_font,
        body_px,
        1,
        COL_PARCHMENT_INK,
        false,
    );
    cursor_y += meta_h + (10.0 * sc).max(5.0);

    // Thin decorative rule above Czech description block.
    canvas.fill_rect(
        content_x,
        cursor_y,
        inner_w,
        (1.0 * sc).max(1.0),
        COL_PARCHMENT_BORDER_INNER,
    );
    cursor_y += (10.0 * sc).max(5.0);

    // Reserve space above footer for 2x2 interactive button grid matching `GM_Carcyclopedia`.
    let btn_gap = (6.0 * sc).max(3.0);
    let btn_h = (28.0 * sc).clamp(16.0, 34.0);
    let btn_area_h = btn_h * 2.0 + btn_gap + (10.0 * sc).max(4.0);
    let btn_area_y = (footer_y - btn_area_h).max(cursor_y);

    // 6. Structured technical specs table (`Label: Value` rows) + wrapped Czech narrative.
    let (specs, narrative_lines) = split_carcyclopedia_specs_and_narrative(&card.description_lines);
    let spec_row_h =
        ((if m_font.is_some() { body_px } else { 8.0 }) + (6.0 * sc).max(3.0)).max(12.0);
    if !specs.is_empty() && cursor_y + spec_row_h < btn_area_y {
        let max_spec_rows = (((btn_area_y - cursor_y - (10.0 * sc).max(4.0)).max(0.0)) / spec_row_h)
            .floor() as usize;
        let vis_specs = specs.len().min(max_spec_rows);
        if vis_specs > 0 {
            let box_pad_y = (4.0 * sc).max(2.0);
            let box_h = vis_specs as f32 * spec_row_h + 2.0 * box_pad_y;
            canvas.fill_rect(content_x, cursor_y, inner_w, box_h, [202, 184, 148, 175]);
            canvas.stroke_rect(
                content_x,
                cursor_y,
                inner_w,
                box_h,
                (1.0 * sc).max(0.8),
                COL_PARCHMENT_BORDER_INNER,
            );
            let spec_px = (body_px * 0.94).clamp(9.0, 16.0);
            let glyph_h = if m_font.is_some() { spec_px } else { 7.0 };
            for (idx, (lbl, val)) in specs.iter().take(vis_specs).enumerate() {
                let ry = cursor_y + box_pad_y + idx as f32 * spec_row_h;
                if idx % 2 == 1 {
                    canvas.fill_rect(
                        content_x + 1.0,
                        ry,
                        (inner_w - 2.0).max(1.0),
                        spec_row_h,
                        [188, 168, 132, 120],
                    );
                }
                let ty = ry + (spec_row_h - glyph_h) * 0.5;
                let lbl_fit = truncate_hud_text(lbl, (max_body_chars / 2).max(8));
                canvas.draw_hud_text(
                    content_x + (6.0 * sc).max(3.0),
                    ty,
                    &lbl_fit,
                    m_font,
                    spec_px,
                    1,
                    COL_PARCHMENT_MUTED_INK,
                    false,
                );
                let val_fit = truncate_hud_text(val, (max_body_chars / 2).max(8));
                let vw = measure_hud_text(&val_fit, m_font, spec_px, 1);
                canvas.draw_hud_text(
                    (content_x + inner_w - vw - (6.0 * sc).max(3.0)).max(content_x),
                    ty,
                    &val_fit,
                    m_font,
                    spec_px,
                    1,
                    COL_PARCHMENT_INK,
                    false,
                );
            }
            cursor_y += box_h + (8.0 * sc).max(4.0);
        }
    }

    let line_step =
        ((if m_font.is_some() { body_px } else { 7.0 }) + (6.0 * sc).max(3.0)).max(10.0);
    let available_h = (btn_area_y - (8.0 * sc).max(4.0) - cursor_y).max(0.0);
    let max_lines = (available_h / line_step).floor().max(0.0) as usize;
    if max_lines > 0 && !narrative_lines.is_empty() {
        let combined_desc = narrative_lines.join("\n");
        let wrapped = wrap_hud_lines(&combined_desc, max_body_chars, max_lines);
        for line in wrapped {
            if cursor_y + line_step * 0.6 > btn_area_y {
                break;
            }
            canvas.draw_hud_text(
                content_x,
                cursor_y,
                &line,
                m_font,
                body_px,
                1,
                COL_PARCHMENT_INK,
                false,
            );
            cursor_y += line_step;
        }
    }

    // 6b. 2x2 interactive showroom button grid (`< Předchozí`, `Další >`, `Otáčení`, `Zpět`).
    if btn_area_y + btn_h * 2.0 + btn_gap <= footer_y + 1.0 {
        let half_w = ((inner_w - btn_gap) * 0.5).max(12.0);
        let btn_px = (body_px * 0.90).clamp(9.0, 15.0);
        let btn_glyph_h = if m_font.is_some() { btn_px } else { 7.0 };
        let rot_label = if card.auto_rotate {
            "Otáčení: ZAP"
        } else {
            "Otáčení: VYP"
        };
        let buttons = [
            (content_x, btn_area_y, "< Předchozí", false),
            (content_x + half_w + btn_gap, btn_area_y, "Další >", false),
            (
                content_x,
                btn_area_y + btn_h + btn_gap,
                rot_label,
                card.auto_rotate,
            ),
            (
                content_x + half_w + btn_gap,
                btn_area_y + btn_h + btn_gap,
                "Zpět [Esc]",
                false,
            ),
        ];
        for (bx, by, label, active) in buttons {
            let bg = if active {
                [144, 26, 20, 210]
            } else {
                [214, 196, 160, 215]
            };
            let fg = if active {
                COL_IVORY_BRIGHT
            } else {
                COL_PARCHMENT_INK
            };
            canvas.fill_rect(bx, by, half_w, btn_h, bg);
            canvas.stroke_rect(
                bx,
                by,
                half_w,
                btn_h,
                (1.1 * sc).max(0.8),
                if active {
                    COL_BRASS_HIGHLIGHT
                } else {
                    COL_PARCHMENT_BORDER_OUTER
                },
            );
            let clean_lbl = clean_hud_localized_text(label);
            let lw = measure_hud_text(&clean_lbl, m_font, btn_px, 1);
            canvas.draw_hud_text(
                bx + (half_w - lw) * 0.5,
                by + (btn_h - btn_glyph_h) * 0.5,
                &clean_lbl,
                m_font,
                btn_px,
                1,
                fg,
                active,
            );
        }
    }

    // 7. Bottom control hint bar.
    let hint_src = if card.footer_hint.trim().is_empty() {
        CarcyclopediaHudCard::DEFAULT_FOOTER_HINT
    } else {
        card.footer_hint.as_str()
    };
    let hint_clean = clean_hud_localized_text(hint_src);
    let max_hint_chars = ((inner_w
        / (if m_font.is_some() {
            footer_px * 0.52
        } else {
            6.0
        }))
    .floor() as usize)
        .max(10);
    let hint_fit = truncate_hud_text(&hint_clean, max_hint_chars);
    let hint_w = measure_hud_text(&hint_fit, m_font, footer_px, 1);
    let hint_x = geom.x + (geom.w - hint_w) * 0.5;
    let hint_h = if m_font.is_some() { footer_px } else { 7.0 };
    let hint_y = footer_y + (geom.footer_h - hint_h) * 0.5;
    canvas.draw_hud_text(
        hint_x,
        hint_y,
        &hint_fit,
        m_font,
        footer_px,
        1,
        COL_PARCHMENT_MUTED_INK,
        false,
    );
}

/// Render the full-screen 1930s Mafia parchment/noir Credits screen (`tables/credits.def`).
pub(super) fn draw_credits_screen_overlay(
    canvas: &mut Canvas<'_>,
    credits: &CreditsOverlay,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as u32;
    let h = canvas.height as u32;
    let wf = w as f32;
    let hf = h as f32;
    let sc = (wf / 800.0).min(hf / 600.0).clamp(0.2, 2.0);
    let paper_tex = assets.and_then(|a| a.menu_paper.as_ref());

    // 1. Noir fullscreen scrim + centered 1930s parchment/noir frame.
    canvas.fill_rect(0.0, 0.0, wf, hf, [8, 7, 6, 224]);
    let pad_x = (wf * 0.07).clamp(0.0, 68.0);
    let pad_y = (hf * 0.05).clamp(0.0, 44.0);
    let px = pad_x;
    let py = pad_y;
    let pw = (wf - 2.0 * pad_x).max(1.0);
    let ph = (hf - 2.0 * pad_y).max(1.0);
    let header_h = (44.0 * sc).min(ph * 0.22).max(1.0);
    let footer_h = (32.0 * sc).min(ph * 0.18).max(1.0);

    canvas.fill_rect(px, py, pw, ph, [22, 17, 14, 244]);
    if let Some(paper) = paper_tex {
        blit_texture_region(
            canvas.rgba,
            w,
            h,
            paper,
            [0, 0, paper.width, paper.height],
            [
                px.round() as i32,
                py.round() as i32,
                pw.round().max(1.0) as i32,
                ph.round().max(1.0) as i32,
            ],
            false,
            0.22,
        );
    }
    canvas.fill_rect(px, py, pw, header_h, COL_MODAL_HEADER_BG);

    let outer_t = (2.0 * sc.clamp(0.6, 1.3)).max(1.0);
    canvas.stroke_rect(px, py, pw, ph, outer_t, COL_BRASS_HIGHLIGHT);
    if pw > 16.0 && ph > 16.0 {
        let inset = outer_t + (3.0 * sc.clamp(0.6, 1.2)).max(1.5);
        canvas.stroke_rect(
            px + inset,
            py + inset,
            (pw - 2.0 * inset).max(1.0),
            (ph - 2.0 * inset).max(1.0),
            (1.0 * sc.clamp(0.6, 1.2)).max(0.8),
            COL_BRASS_OUTER,
        );
    }

    let body_top = py + header_h + (4.0 * sc).max(2.0);
    let footer_y = py + ph - footer_h;
    let body_bottom = (footer_y - (4.0 * sc).max(2.0)).max(body_top);
    canvas.fill_rect(
        px + outer_t,
        py + header_h,
        (pw - 2.0 * outer_t).max(1.0),
        (1.4 * sc).max(1.0),
        COL_BRASS_OUTER,
    );
    canvas.fill_rect(
        px + outer_t,
        footer_y,
        (pw - 2.0 * outer_t).max(1.0),
        (1.0 * sc).max(1.0),
        COL_BRASS_SHADOW,
    );

    if sc < 0.35 || pw < 80.0 || ph < 64.0 {
        return;
    }

    let t_font = title_font(assets);
    let m_font = menu_font(assets);
    let header_scale: i32 = if sc >= 0.85 { 2 } else { 1 };
    let header_px = (20.0 * sc.clamp(0.7, 1.2)).clamp(12.0, 26.0);
    let heading_px = (18.0 * sc.clamp(0.7, 1.2)).clamp(11.0, 22.0);
    let body_px = (14.0 * sc.clamp(0.7, 1.15)).clamp(9.5, 17.0);
    let footer_px = (11.5 * sc.clamp(0.7, 1.15)).clamp(8.5, 14.0);

    // 2. Header title.
    let header_clean = clean_hud_localized_text(&credits.header);
    let hw = measure_hud_text(&header_clean, t_font, header_px, header_scale);
    let hh = if t_font.is_some() {
        header_px
    } else {
        (7 * header_scale) as f32
    };
    canvas.draw_hud_text(
        px + (pw - hw) * 0.5,
        py + (header_h - hh) * 0.5,
        &header_clean,
        t_font,
        header_px,
        header_scale,
        COL_BRASS_HIGHLIGHT,
        true,
    );

    // 3. Scrolling authentic `tables/credits.def` entries clipped strictly inside body_top..body_bottom.
    let scroll_y = sanitize_finite(credits.scroll_y).max(0.0);
    let body_h = (body_bottom - body_top).max(1.0);
    let y_scale = body_h / 600.0;
    let center_x = px + pw * 0.5;
    let max_full_chars = ((pw - 24.0 * sc) / (if m_font.is_some() { body_px * 0.5 } else { 6.0 }))
        .floor()
        .max(8.0) as usize;
    let max_half_chars = (max_full_chars / 2).max(6);

    for line in &credits.lines {
        if !line.y.is_finite() {
            continue;
        }
        let rel_design_y = line.y - scroll_y;
        let screen_y = body_top + rel_design_y * y_scale;
        if screen_y < body_top - 4.0 || screen_y > body_bottom - body_px * 0.9 {
            continue;
        }
        match line.credit_type {
            crate::load_save_ui::CREDIT_HEADING | crate::load_save_ui::CREDIT_HEADING_LINE => {
                let text = if !line.title.trim().is_empty() {
                    clean_hud_localized_text(&line.title)
                } else {
                    clean_hud_localized_text(&line.text)
                };
                if !text.is_empty() {
                    let fit = truncate_hud_text(&text, max_full_chars);
                    let tw = measure_hud_text(&fit, t_font, heading_px, 1);
                    canvas.draw_hud_text(
                        center_x - tw * 0.5,
                        screen_y,
                        &fit,
                        t_font,
                        heading_px,
                        1,
                        COL_BRASS_HIGHLIGHT,
                        true,
                    );
                }
            }
            crate::load_save_ui::CREDIT_TITLE_NAME => {
                let title = clean_hud_localized_text(&line.title);
                let name = clean_hud_localized_text(&line.text);
                if !title.is_empty() {
                    let fit = truncate_hud_text(&title, max_full_chars);
                    let tw = measure_hud_text(&fit, t_font, heading_px, 1);
                    canvas.draw_hud_text(
                        center_x - tw * 0.5,
                        screen_y,
                        &fit,
                        t_font,
                        heading_px,
                        1,
                        COL_BRASS_HIGHLIGHT,
                        true,
                    );
                }
                let name_y = screen_y + (24.0 * y_scale).max(body_px * 0.9);
                if !name.is_empty() && name_y <= body_bottom - body_px * 0.9 {
                    let fit = truncate_hud_text(&name, max_full_chars);
                    let tw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        center_x - tw * 0.5,
                        name_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY_BRIGHT,
                        true,
                    );
                }
            }
            crate::load_save_ui::CREDIT_TITLE_BESIDE => {
                let left = clean_hud_localized_text(&line.title);
                let right = clean_hud_localized_text(&line.text);
                if !left.is_empty() {
                    let fit = truncate_hud_text(&left, max_half_chars);
                    let lw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        (center_x - 10.0 * sc - lw).max(px + 8.0 * sc),
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_BRASS_OUTER,
                        true,
                    );
                }
                if !right.is_empty() {
                    let fit = truncate_hud_text(&right, max_half_chars);
                    canvas.draw_hud_text(
                        center_x + 10.0 * sc,
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY,
                        true,
                    );
                }
            }
            crate::load_save_ui::CREDIT_TWO_NAMES => {
                let left = clean_hud_localized_text(&line.text);
                let right = clean_hud_localized_text(&line.text2);
                if !left.is_empty() {
                    let fit = truncate_hud_text(&left, max_half_chars);
                    let lw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        px + pw * 0.25 - lw * 0.5,
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY,
                        true,
                    );
                }
                if !right.is_empty() {
                    let fit = truncate_hud_text(&right, max_half_chars);
                    let rw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        px + pw * 0.75 - rw * 0.5,
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY,
                        true,
                    );
                }
            }
            crate::load_save_ui::CREDIT_TITLE => {
                let title = clean_hud_localized_text(&line.title);
                if !title.is_empty() {
                    let fit = truncate_hud_text(&title, max_full_chars);
                    let tw = measure_hud_text(&fit, t_font, body_px, 1);
                    canvas.draw_hud_text(
                        center_x - tw * 0.5,
                        screen_y,
                        &fit,
                        t_font,
                        body_px,
                        1,
                        COL_BRASS_HIGHLIGHT,
                        true,
                    );
                }
            }
            crate::load_save_ui::CREDIT_NAME => {
                let name = clean_hud_localized_text(&line.text);
                if !name.is_empty() {
                    let fit = truncate_hud_text(&name, max_full_chars);
                    let tw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        center_x - tw * 0.5,
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY,
                        true,
                    );
                }
            }
            _ => {
                let left = clean_hud_localized_text(&line.text);
                let right = clean_hud_localized_text(&line.text2);
                if !left.is_empty() {
                    let fit = truncate_hud_text(&left, max_half_chars);
                    let lw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        (center_x - 10.0 * sc - lw).max(px + 8.0 * sc),
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_CREAM_MUTED,
                        true,
                    );
                }
                if !right.is_empty() {
                    let fit = truncate_hud_text(&right, max_half_chars);
                    canvas.draw_hud_text(
                        center_x + 10.0 * sc,
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY,
                        true,
                    );
                }
            }
        }
    }

    // 4. Footer hint bar.
    let footer_clean = clean_hud_localized_text(&credits.footer_hint);
    if !footer_clean.is_empty() {
        let fit = truncate_hud_text(&footer_clean, max_full_chars);
        let fw = measure_hud_text(&fit, m_font, footer_px, 1);
        let fh = if m_font.is_some() { footer_px } else { 7.0 };
        canvas.draw_hud_text(
            px + (pw - fw) * 0.5,
            footer_y + (footer_h - fh) * 0.5,
            &fit,
            m_font,
            footer_px,
            1,
            COL_CREAM_MUTED,
            true,
        );
    }
}
