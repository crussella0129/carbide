//! Pure Voronoi interaction helpers — seed drag, proximity fade, widget pop-out,
//! Enter-advance history walk, and screen-rect marquee selection.

use carbide_core::SheetId;
use carbide_formula::WorkbookEngine;
use carbide_tess::voronoi::{VoronoiCoord, VoronoiLattice};
use carbide_tess::{Lattice, Point2};
use eframe::egui;

use crate::clipboard::{Clipboard, PasteMode, SourceLattice};
use crate::format::FormatMap;
use crate::note::NoteMap;
use crate::widget::Widgets;

/// Minimum, maximum, and multiplicative step for user zoom on the Voronoi canvas.
pub(super) const VORONOI_ZOOM_MIN: f32 = 0.25;
pub(super) const VORONOI_ZOOM_MAX: f32 = 4.0;
pub(super) const VORONOI_ZOOM_STEP: f32 = 1.25;

/// Linear mapping between Voronoi lattice coordinates (inside custom
/// `bounds`) and screen pixels inside `panel_rect`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct VoronoiViewport {
    pub(super) origin: egui::Pos2,
    pub(super) bounds_center: Point2,
    pub(super) scale: f32,
}

impl VoronoiViewport {
    /// Fit `bounds` inside `panel_rect` with padding and apply `user_zoom`,
    /// guaranteeing a strictly positive finite `scale` even on zero-area panels.
    pub(super) fn from_panel(
        panel_rect: egui::Rect,
        bounds: carbide_tess::Rect,
        user_zoom: f32,
    ) -> Self {
        let bounds_center = Point2::new(
            (bounds.min.x + bounds.max.x) * 0.5,
            (bounds.min.y + bounds.max.y) * 0.5,
        );
        let bw = (bounds.max.x - bounds.min.x).max(1e-3);
        let bh = (bounds.max.y - bounds.min.y).max(1e-3);
        let pad = 24.0_f32;
        let avail_w = (panel_rect.width() - 2.0 * pad).max(40.0);
        let avail_h = (panel_rect.height() - 2.0 * pad).max(40.0);
        let fit_scale = (avail_w / bw).min(avail_h / bh).clamp(0.1, 10.0);
        let zoom = if user_zoom.is_finite() {
            user_zoom.clamp(VORONOI_ZOOM_MIN, VORONOI_ZOOM_MAX)
        } else {
            1.0
        };
        let scale = (fit_scale * zoom).clamp(1e-4, 40.0);
        Self {
            origin: panel_rect.center(),
            bounds_center,
            scale,
        }
    }

    pub(super) fn lattice_to_screen(&self, p: Point2) -> egui::Pos2 {
        egui::pos2(
            self.origin.x + (p.x - self.bounds_center.x) * self.scale,
            self.origin.y + (p.y - self.bounds_center.y) * self.scale,
        )
    }

    pub(super) fn screen_to_lattice(&self, p: egui::Pos2) -> Point2 {
        let inv = 1.0 / self.scale.max(1e-4);
        Point2::new(
            self.bounds_center.x + (p.x - self.origin.x) * inv,
            self.bounds_center.y + (p.y - self.origin.y) * inv,
        )
    }

    pub(super) fn screen_delta_to_lattice(&self, d: egui::Vec2) -> [f32; 2] {
        let inv = 1.0 / self.scale.max(1e-4);
        [d.x * inv, d.y * inv]
    }

    pub(super) fn bounds_screen_rect(&self, bounds: carbide_tess::Rect) -> egui::Rect {
        let min = self.lattice_to_screen(bounds.min);
        let max = self.lattice_to_screen(bounds.max);
        egui::Rect::from_two_pos(min, max)
    }
}

/// Editable text draft for the floating `Voronoi bounds` dialog.
#[derive(Debug, Clone, Default)]
pub(super) struct VoronoiBoundsDraft {
    pub(super) min_x: String,
    pub(super) min_y: String,
    pub(super) max_x: String,
    pub(super) max_y: String,
}

impl VoronoiBoundsDraft {
    pub(super) fn from_bounds(bounds: [f32; 4]) -> Self {
        Self {
            min_x: format!("{}", bounds[0]),
            min_y: format!("{}", bounds[1]),
            max_x: format!("{}", bounds[2]),
            max_y: format!("{}", bounds[3]),
        }
    }

    pub(super) fn parse(&self) -> Result<[f32; 4], String> {
        let parse_one = |s: &str, label: &str| -> Result<f32, String> {
            let v: f32 = s
                .trim()
                .parse()
                .map_err(|_| format!("{label} must be a valid number"))?;
            if !v.is_finite() {
                return Err(format!("{label} must be finite"));
            }
            Ok(v)
        };
        let min_x = parse_one(&self.min_x, "Min X")?;
        let min_y = parse_one(&self.min_y, "Min Y")?;
        let max_x = parse_one(&self.max_x, "Max X")?;
        let max_y = parse_one(&self.max_y, "Max Y")?;
        if min_x >= max_x {
            return Err("Min X must be strictly less than Max X".into());
        }
        if min_y >= max_y {
            return Err("Min Y must be strictly less than Max Y".into());
        }
        Ok([min_x, min_y, max_x, max_y])
    }
}

/// The `V(N)` address string for a Voronoi coord — matches the
/// canonical form `carbide-tess`'s voronoi lattice emits.
pub(super) fn voronoi_address(c: VoronoiCoord) -> String {
    format!("V({})", c.0)
}

/// Inset (lattice units) kept between a dragged seed and the bounding box,
/// so a seed can't be dragged onto the boundary where its cell degenerates.
pub(super) const VORONOI_DRAG_INSET: f32 = 2.0;

/// Apply a seed-handle drag: return a copy of `seeds` with element `idx`
/// translated by lattice-space `delta` and clamped to `bounds` minus a safe
/// inset (`<= VORONOI_DRAG_INSET`, capped at 25% of each axis span so small
/// custom bounds never panic `f32::clamp`). An out-of-range `idx` returns the
/// seeds unchanged.
pub(super) fn apply_seed_drag(
    seeds: &[[f32; 2]],
    idx: usize,
    delta: [f32; 2],
    bounds: [f32; 4],
) -> Vec<[f32; 2]> {
    let mut out = seeds.to_vec();
    if let Some(s) = out.get_mut(idx) {
        let inset_x = VORONOI_DRAG_INSET.min(((bounds[2] - bounds[0]) * 0.25).max(0.0));
        let inset_y = VORONOI_DRAG_INSET.min(((bounds[3] - bounds[1]) * 0.25).max(0.0));
        let min_x = bounds[0] + inset_x;
        let min_y = bounds[1] + inset_y;
        let max_x = (bounds[2] - inset_x).max(min_x);
        let max_y = (bounds[3] - inset_y).max(min_y);
        s[0] = (s[0] + delta[0]).clamp(min_x, max_x);
        s[1] = (s[1] + delta[1]).clamp(min_y, max_y);
    }
    out
}

/// Zoom-aware wrapper around [`apply_seed_drag`]: divides `screen_delta` by
/// `scale` so a seed tracks the pointer identically at any zoom level.
pub(super) fn apply_seed_drag_scaled(
    seeds: &[[f32; 2]],
    idx: usize,
    screen_delta: [f32; 2],
    bounds: [f32; 4],
    scale: f32,
) -> Vec<[f32; 2]> {
    let vp = VoronoiViewport {
        origin: egui::Pos2::ZERO,
        bounds_center: Point2::ZERO,
        scale,
    };
    let delta = vp.screen_delta_to_lattice(egui::vec2(screen_delta[0], screen_delta[1]));
    apply_seed_drag(seeds, idx, delta, bounds)
}

/// The Voronoi render cache for `sid`, read from the engine (the single
/// source of truth for seed geometry, ADR-012). Falls back to the default
/// lattice if the sheet has no Voronoi config. Pure (no egui) so the
/// load/post-drag resync is unit-testable.
pub(super) fn synced_voronoi_lattice(engine: &WorkbookEngine, sid: SheetId) -> VoronoiLattice {
    engine.voronoi_lattice(sid).unwrap_or_default()
}

/// Every Voronoi cell whose centroid (in screen space, i.e. `origin +
/// lattice_centroid`) falls inside `screen_rect`. The unified marquee rule
/// for a tessellation without rect-indexed coords (ADR-013). A degenerate
/// rect (zero width or height) returns an empty `Vec`.
/// Voronoi seed-handle proximity fade thresholds (ADR-014, lattice units).
/// Within `INNER` of the cursor the handle is fully opaque; past `OUTER`
/// it's invisible; between the two it fades linearly.
pub(super) const SEED_FADE_INNER: f32 = 40.0;
pub(super) const SEED_FADE_OUTER: f32 = 80.0;
/// Maximum alpha for the seed-handle fill (below 255 so the dot reads as
/// a marker rather than a fully-opaque blob over cell content).
pub(super) const SEED_FADE_MAX_ALPHA: u8 = 225;

/// Distance-to-alpha mapping for the seed-handle proximity fade (ADR-014).
/// Piecewise: `[<=INNER] = MAX`, `[>=OUTER] = 0`, linear in between. Pure
/// (no egui types) so the per-frame per-seed decision is unit-testable
/// without a render context.
pub(super) fn fade_alpha(distance: f32) -> u8 {
    if distance <= SEED_FADE_INNER {
        SEED_FADE_MAX_ALPHA
    } else if distance >= SEED_FADE_OUTER {
        0
    } else {
        ((SEED_FADE_OUTER - distance) / (SEED_FADE_OUTER - SEED_FADE_INNER)
            * SEED_FADE_MAX_ALPHA as f32) as u8
    }
}

/// Per-frame per-seed alpha for the Voronoi handle proximity fade
/// (ADR-014 / C-008 partial). Priority order: **dragged > fade > no-hover.**
///
/// - Any seed at `dragging_index` always gets full opacity (the user is
///   actively interacting with it, mustn't disappear if the pointer leaves
///   the panel mid-drag).
/// - Otherwise, with a cursor present, each seed's alpha is
///   `fade_alpha(distance(seed, cursor))`.
/// - With no cursor and no drag, every seed is invisible (alpha `0`).
///
/// Pure (no egui types beyond `Pos2`) so the per-frame decision is
/// unit-testable without a render context.
pub(super) fn seed_handle_alphas(
    cursor: Option<egui::Pos2>,
    seeds_screen: &[egui::Pos2],
    dragging_index: Option<usize>,
) -> Vec<u8> {
    seeds_screen
        .iter()
        .enumerate()
        .map(|(i, seed)| {
            if Some(i) == dragging_index {
                SEED_FADE_MAX_ALPHA
            } else if let Some(c) = cursor {
                fade_alpha((*seed - c).length())
            } else {
                0
            }
        })
        .collect()
}

/// Pop-out offset distance (lattice units) for a widget whose centroid
/// would otherwise sit under a visible seed handle. Larger than the
/// handle's 5px hit radius plus a comfort margin (ADR-014).
pub(super) const WIDGET_POP_OUT_OFFSET: f32 = 30.0;

/// When a Voronoi widget cell's seed handle is visible (cursor near), the
/// widget moves to a side of the centroid so its click target isn't
/// occluded by the handle (ADR-014). Tries `[+x, -x, +y, -y]` offsets at
/// `offset` (lattice units), returns the first center where
/// `cell_at(candidate) == Some(seed_coord)` (i.e. the candidate still
/// falls in this cell's polygon). Falls back to `centroid` when no side
/// has clearance.
///
/// **Coord space:** all positions are lattice-space. The caller maps the
/// returned `Vec2` to screen via `egui::pos2(origin.x + result.x, origin.y
/// + result.y)`. Precondition: 1 lattice unit == 1 screen pixel with no
/// zoom (ADR-013 C-006); a future zoom feature must scale `offset` first.
pub(super) fn pop_out_widget_center<F: Fn(Point2) -> Option<VoronoiCoord>>(
    centroid: Point2,
    offset: f32,
    seed_coord: VoronoiCoord,
    cell_at: F,
) -> Point2 {
    let candidates = [
        Point2::new(centroid.x + offset, centroid.y), // right
        Point2::new(centroid.x - offset, centroid.y), // left
        Point2::new(centroid.x, centroid.y + offset), // down
        Point2::new(centroid.x, centroid.y - offset), // up
    ];
    candidates
        .into_iter()
        .find(|&p| cell_at(p) == Some(seed_coord))
        .unwrap_or(centroid)
}

/// Zoom-aware wrapper around [`pop_out_widget_center`]: converts a desired
/// screen-point pop-out distance into lattice units using `1 / scale`.
pub(super) fn pop_out_widget_center_scaled<F: Fn(Point2) -> Option<VoronoiCoord>>(
    centroid: Point2,
    screen_offset: f32,
    scale: f32,
    seed_coord: VoronoiCoord,
    cell_at: F,
) -> Point2 {
    let lattice_offset = screen_offset / scale.max(1e-4);
    pop_out_widget_center(centroid, lattice_offset, seed_coord, cell_at)
}

/// Pick the next Voronoi cell for an Enter-advance traversal (ADR-014 F3).
/// Filters `candidates` to those that are NOT `current` (defensive — a
/// well-formed `Lattice::neighbors` never returns self, but we exclude it
/// anyway) and NOT in `history`. From the survivors, picks the one whose
/// centroid is closest to `current_centroid` (Euclidean distance); ties
/// break by lowest `VoronoiCoord` index for determinism. Returns `None`
/// when no candidate qualifies — Enter stops at that point.
///
/// Pure (no engine, no egui) so the history-traversal decision is
/// unit-testable. The caller assembles `(coord, centroid)` pairs from
/// `Lattice::neighbors(current)` + `Lattice::centroid(neighbor)`.
pub(super) fn pick_next_voronoi(
    current: VoronoiCoord,
    current_centroid: Point2,
    candidates: &[(VoronoiCoord, Point2)],
    history: &[VoronoiCoord],
) -> Option<VoronoiCoord> {
    candidates
        .iter()
        .filter(|(c, _)| *c != current && !history.contains(c))
        .min_by(|(a_c, a_p), (b_c, b_p)| {
            let da = (*a_p - current_centroid).length_squared();
            let db = (*b_p - current_centroid).length_squared();
            // Tie-break by lowest index when distances are equal.
            da.partial_cmp(&db)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a_c.0.cmp(&b_c.0))
        })
        .map(|(c, _)| *c)
}

/// Apply one Voronoi Enter-advance step (ADR-014 F3). Pure-over-engine
/// so the history mutation + bounded-queue cap is testable with just a
/// `WorkbookEngine` (no full `CarbideApp`). Returns the next cursor
/// `VoronoiCoord` to collapse to, or `None` if Enter should stop.
/// Mutates `history` in place: on a successful pick, pushes `current`
/// onto the back and pops the front while length > `N-1`.
///
/// Defensive: returns `None` (and leaves history untouched) if `current`
/// is out of range for the current lattice — e.g. after a workbook reload
/// to a smaller seed set before `rebind_sheet_ids` clears the history.
pub(super) fn voronoi_advance_step(
    engine: &WorkbookEngine,
    sheet: SheetId,
    current: VoronoiCoord,
    history: &mut std::collections::VecDeque<VoronoiCoord>,
) -> Option<VoronoiCoord> {
    let lattice = engine.voronoi_lattice(sheet)?;
    if (current.0 as usize) >= lattice.len() {
        return None;
    }
    let current_centroid = lattice.centroid(current);
    let candidates: Vec<(VoronoiCoord, Point2)> = lattice
        .neighbors(current)
        .into_iter()
        .map(|(_dir, c)| (c, lattice.centroid(c)))
        .collect();
    let history_vec: Vec<VoronoiCoord> = history.iter().copied().collect();
    let pick = pick_next_voronoi(current, current_centroid, &candidates, &history_vec)?;
    let cap = lattice.len().saturating_sub(1);
    history.push_back(current);
    while history.len() > cap {
        history.pop_front();
    }
    Some(pick)
}

#[cfg(test)]
pub(super) fn cells_in_screen_rect(
    lattice: &VoronoiLattice,
    screen_rect: egui::Rect,
    origin: egui::Pos2,
) -> Vec<VoronoiCoord> {
    if screen_rect.width() <= 0.0 || screen_rect.height() <= 0.0 {
        return Vec::new();
    }
    (0..lattice.len() as u32)
        .map(VoronoiCoord)
        .filter(|&coord| {
            let c = lattice.centroid(coord);
            let p = egui::pos2(origin.x + c.x, origin.y + c.y);
            screen_rect.contains(p)
        })
        .collect()
}

/// Zoom/bounds-aware variant of [`cells_in_screen_rect`] using [`VoronoiViewport`].
pub(super) fn cells_in_screen_rect_vp(
    lattice: &VoronoiLattice,
    screen_rect: egui::Rect,
    vp: VoronoiViewport,
) -> Vec<VoronoiCoord> {
    if screen_rect.width() <= 0.0 || screen_rect.height() <= 0.0 {
        return Vec::new();
    }
    (0..lattice.len() as u32)
        .map(VoronoiCoord)
        .filter(|&coord| screen_rect.contains(vp.lattice_to_screen(lattice.centroid(coord))))
        .collect()
}

/// Compact Voronoi UI metadata (`FormatMap`, `Widgets`, `NoteMap`) after deleting
/// seed `removed`, dropping `VoronoiCoord(removed)` and decrementing `i > removed`.
pub(super) fn remap_voronoi_ui_on_delete(
    formats: &mut FormatMap<VoronoiCoord>,
    widgets: &mut Widgets<VoronoiCoord>,
    notes: &mut NoteMap<VoronoiCoord>,
    removed: u32,
) {
    let shift = |c: VoronoiCoord| -> Option<VoronoiCoord> {
        if c.0 == removed {
            None
        } else if c.0 > removed {
            Some(VoronoiCoord(c.0 - 1))
        } else {
            Some(c)
        }
    };
    let next_formats: Vec<(VoronoiCoord, crate::format::CellFormat)> = formats
        .iter()
        .filter_map(|(&k, v)| shift(k).map(|nk| (nk, v.clone())))
        .collect();
    formats.replace_with(next_formats);

    let next_widgets: Vec<(VoronoiCoord, crate::widget::WidgetKind)> = widgets
        .iter()
        .filter_map(|(&k, &v)| shift(k).map(|nk| (nk, v)))
        .collect();
    widgets.replace_with(next_widgets);

    let next_notes: Vec<(VoronoiCoord, String)> = notes
        .iter()
        .filter_map(|(&k, v)| shift(k).map(|nk| (nk, v.to_string())))
        .collect();
    notes.replace_with(next_notes);
}

/// Build the destination writes and written coordinates when pasting
/// `clipboard` onto a Voronoi sheet starting at `cursor` (`V(cursor.0 + i)`),
/// truncating cleanly at `lattice_len`. Same-lattice `PasteMode::Normal`
/// preserves raw formulas; cross-lattice or `PasteMode::ValuesOnly` writes
/// evaluated literals via `Clipboard::paste_text`.
pub(super) fn voronoi_paste_targets(
    clipboard: &Clipboard,
    cursor: VoronoiCoord,
    lattice_len: u32,
    mode: PasteMode,
) -> (Vec<(String, Option<String>)>, Vec<VoronoiCoord>) {
    let mut targets = Vec::new();
    let mut coords = Vec::new();
    for (i, (_, _, cell)) in clipboard.entries().enumerate() {
        let Some(idx) = cursor.0.checked_add(i as u32) else {
            break;
        };
        if idx >= lattice_len {
            break;
        }
        let coord = VoronoiCoord(idx);
        let source = clipboard.paste_text(cell, SourceLattice::Voronoi, mode);
        targets.push((voronoi_address(coord), source));
        coords.push(coord);
    }
    (targets, coords)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::CopiedCell;

    fn formula(source: &str, value: &str) -> CopiedCell {
        CopiedCell {
            source: Some(source.to_string()),
            value: Some(value.to_string()),
        }
    }

    #[test]
    fn voronoi_paste_targets_same_lattice_preserves_formulas_and_selection() {
        let clip = Clipboard::capture(
            1,
            2,
            vec![formula("=V(0)+1", "11"), formula("=V(1)*2", "20")],
            SourceLattice::Voronoi,
        );
        let (targets, coords) = voronoi_paste_targets(&clip, VoronoiCoord(3), 8, PasteMode::Normal);
        assert_eq!(
            targets,
            vec![
                ("V(3)".to_string(), Some("=V(0)+1".to_string())),
                ("V(4)".to_string(), Some("=V(1)*2".to_string())),
            ]
        );
        assert_eq!(coords, vec![VoronoiCoord(3), VoronoiCoord(4)]);
    }

    #[test]
    fn voronoi_paste_targets_cross_lattice_and_values_only_degrade_to_literals() {
        let from_square = Clipboard::capture(
            2,
            1,
            vec![formula("=SUM(A1:A3)", "42"), formula("=B1", "hi")],
            SourceLattice::Square,
        );
        let (targets, coords) =
            voronoi_paste_targets(&from_square, VoronoiCoord(1), 8, PasteMode::Normal);
        assert_eq!(
            targets,
            vec![
                ("V(1)".to_string(), Some("42".to_string())),
                ("V(2)".to_string(), Some("hi".to_string())),
            ]
        );
        assert_eq!(coords, vec![VoronoiCoord(1), VoronoiCoord(2)]);

        let from_voronoi = Clipboard::capture(
            1,
            1,
            vec![formula("=V(0)*10", "50")],
            SourceLattice::Voronoi,
        );
        let (val_targets, _) =
            voronoi_paste_targets(&from_voronoi, VoronoiCoord(0), 8, PasteMode::ValuesOnly);
        assert_eq!(
            val_targets,
            vec![("V(0)".to_string(), Some("50".to_string()))]
        );
    }

    #[test]
    fn voronoi_paste_targets_truncates_at_lattice_len() {
        let clip = Clipboard::capture(
            1,
            3,
            vec![formula("1", "1"), formula("2", "2"), formula("3", "3")],
            SourceLattice::Voronoi,
        );
        let (targets, coords) = voronoi_paste_targets(&clip, VoronoiCoord(6), 8, PasteMode::Normal);
        assert_eq!(
            targets,
            vec![
                ("V(6)".to_string(), Some("1".to_string())),
                ("V(7)".to_string(), Some("2".to_string())),
            ]
        );
        assert_eq!(coords, vec![VoronoiCoord(6), VoronoiCoord(7)]);
    }

    #[test]
    fn voronoi_viewport_round_trips_and_guards_zero_area() {
        let bounds = carbide_tess::Rect {
            min: Point2::new(-100.0, -50.0),
            max: Point2::new(300.0, 150.0),
        };
        for zoom in [0.5_f32, 1.0, 2.0] {
            let vp = VoronoiViewport::from_panel(
                egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0)),
                bounds,
                zoom,
            );
            assert!(vp.scale.is_finite() && vp.scale > 0.0);
            for pt in [
                Point2::new(-100.0, -50.0),
                Point2::new(100.0, 50.0),
                Point2::new(250.0, -25.0),
            ] {
                let back = vp.screen_to_lattice(vp.lattice_to_screen(pt));
                assert!((back.x - pt.x).abs() < 1e-3 && (back.y - pt.y).abs() < 1e-3);
            }
            let d = vp.screen_delta_to_lattice(egui::vec2(20.0, -10.0));
            assert!((d[0] - 20.0 / vp.scale).abs() < 1e-4);
            assert!((d[1] + 10.0 / vp.scale).abs() < 1e-4);
            let rect = vp.bounds_screen_rect(bounds);
            assert!(rect.width() > 0.0 && rect.height() > 0.0);
        }
        const { assert!(VORONOI_ZOOM_STEP > 1.0) };
        // Zero-area panel yields strictly positive finite scale.
        let zero_vp = VoronoiViewport::from_panel(egui::Rect::ZERO, bounds, 1.0);
        assert!(zero_vp.scale.is_finite() && zero_vp.scale >= 1e-4);
    }

    #[test]
    fn apply_seed_drag_scaled_and_narrow_bounds_clamp() {
        let moved = apply_seed_drag_scaled(
            &[[0.0, 0.0], [50.0, 50.0]],
            0,
            [20.0, -10.0],
            [-100.0, -100.0, 100.0, 100.0],
            2.0,
        );
        assert_eq!(moved[0], [10.0, -5.0]);

        // Narrow bounds (< 4x4) must clamp cleanly without panicking.
        let narrow = apply_seed_drag(&[[2.0, 2.0]], 0, [50.0, -50.0], [0.0, 0.0, 4.0, 4.0]);
        assert!(narrow[0][0] >= 1.0 && narrow[0][0] <= 3.0);
        assert!(narrow[0][1] >= 1.0 && narrow[0][1] <= 3.0);
    }

    #[test]
    fn pop_out_widget_center_scaled_scales_offset_by_zoom() {
        let p = pop_out_widget_center_scaled(
            Point2::new(10.0, 20.0),
            30.0,
            2.0,
            VoronoiCoord(0),
            |_| Some(VoronoiCoord(0)),
        );
        assert!((p.x - 25.0).abs() < 1e-4);
        assert!((p.y - 20.0).abs() < 1e-4);
    }

    #[test]
    fn cells_in_screen_rect_vp_selects_under_asymmetric_bounds_and_zoom() {
        let bounds = carbide_tess::Rect {
            min: Point2::new(0.0, 0.0),
            max: Point2::new(200.0, 200.0),
        };
        let lat = VoronoiLattice::new(
            vec![
                Point2::new(20.0, 20.0),
                Point2::new(100.0, 100.0),
                Point2::new(180.0, 180.0),
            ],
            bounds,
        )
        .unwrap();
        let vp = VoronoiViewport::from_panel(
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(500.0, 500.0)),
            bounds,
            1.5,
        );
        let p0 = vp.lattice_to_screen(lat.centroid(VoronoiCoord(0)));
        let p1 = vp.lattice_to_screen(lat.centroid(VoronoiCoord(1)));
        let rect = egui::Rect::from_min_max(p0 - egui::vec2(5.0, 5.0), p1 + egui::vec2(5.0, 5.0));
        assert_eq!(
            cells_in_screen_rect_vp(&lat, rect, vp),
            vec![VoronoiCoord(0), VoronoiCoord(1)]
        );
    }

    #[test]
    fn remap_voronoi_ui_on_delete_compacts_formats_widgets_and_notes() {
        use crate::widget::WidgetKind;

        let mut formats: FormatMap<VoronoiCoord> = FormatMap::new();
        formats.update(VoronoiCoord(0), |f| f.bold = true);
        formats.update(VoronoiCoord(1), |f| f.italic = true);
        formats.update(VoronoiCoord(3), |f| f.underline = true);

        let mut widgets: Widgets<VoronoiCoord> = Widgets::default();
        widgets.set_toggle(VoronoiCoord(1), true);
        widgets.set_button(VoronoiCoord(2), true);

        let mut notes: NoteMap<VoronoiCoord> = NoteMap::new();
        notes.set(VoronoiCoord(0), "keep");
        notes.set(VoronoiCoord(1), "drop");
        notes.set(VoronoiCoord(2), "shift");

        remap_voronoi_ui_on_delete(&mut formats, &mut widgets, &mut notes, 1);

        assert!(formats.get(VoronoiCoord(0)).bold);
        assert!(!formats.get(VoronoiCoord(1)).italic);
        assert!(formats.get(VoronoiCoord(2)).underline);
        assert!(widgets.kind(VoronoiCoord(0)).is_none());
        assert_eq!(widgets.kind(VoronoiCoord(1)), Some(WidgetKind::Button));
        assert_eq!(notes.get(VoronoiCoord(0)), "keep");
        assert_eq!(notes.get(VoronoiCoord(1)), "shift");
        assert_eq!(notes.count(), 2);
    }

    #[test]
    fn voronoi_bounds_draft_parses_and_rejects_invalid() {
        let ok = VoronoiBoundsDraft::from_bounds([-100.0, -50.0, 100.0, 50.0]);
        assert_eq!(ok.parse().unwrap(), [-100.0, -50.0, 100.0, 50.0]);

        let mut inverted = ok.clone();
        inverted.min_x = "120".into();
        assert!(inverted.parse().is_err());

        let mut nan = ok.clone();
        nan.max_y = "NaN".into();
        assert!(nan.parse().is_err());

        let mut text = ok;
        text.min_y = "abc".into();
        assert!(text.parse().is_err());
    }
}
