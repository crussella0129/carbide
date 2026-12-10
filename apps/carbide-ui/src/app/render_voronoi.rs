//! Voronoi-lattice rendering, seed-handle drag/fade, widget pop-out, and marquee selection.

use carbide_core::CellValue;
use carbide_tess::voronoi::VoronoiCoord;
use carbide_tess::{Lattice, Point2};
use eframe::egui;

use crate::clipboard::PasteMode;
use crate::format;
use crate::formula_mode;
use crate::widget;

use super::helpers::{draw_text_decorations, error_detail};
use super::types::{CellId, EditState};
use super::voronoi_helpers::{
    apply_seed_drag_scaled, cells_in_screen_rect_vp, fade_alpha, pop_out_widget_center_scaled,
    seed_handle_alphas, synced_voronoi_lattice, voronoi_address, VoronoiViewport, VORONOI_ZOOM_MAX,
    VORONOI_ZOOM_MIN, VORONOI_ZOOM_STEP, WIDGET_POP_OUT_OFFSET,
};
use super::CarbideApp;

impl CarbideApp {
    /// Render the Voronoi sheet — Demo C from the launch brief. Every cell
    /// polygon, label, note dot, selection/cut marquee, Toggle/Button widget,
    /// seed handle, add-seed placement, and in-cell edit overlay projects through
    /// [`VoronoiViewport`] so custom bounds and zoom stay consistent.
    pub(super) fn draw_voronoi_grid(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size();
        let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        let frozen = self.engine.voronoi_frozen(self.voronoi.sheet_id);
        if frozen {
            self.voronoi_add_seed_mode = false;
        }
        let add_seed_active = self.voronoi_add_seed_mode && !frozen;
        if add_seed_active && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }

        // Ctrl + mouse wheel adjusts Voronoi canvas zoom cleanly.
        if response.hovered() {
            let scroll_y = ui.input(|i| {
                if i.modifiers.ctrl {
                    i.smooth_scroll_delta.y
                } else {
                    0.0
                }
            });
            if scroll_y.abs() > 0.5 {
                let factor = if scroll_y > 0.0 {
                    VORONOI_ZOOM_STEP
                } else {
                    1.0 / VORONOI_ZOOM_STEP
                };
                self.voronoi_zoom =
                    (self.voronoi_zoom * factor).clamp(VORONOI_ZOOM_MIN, VORONOI_ZOOM_MAX);
            }
        }

        let vp = VoronoiViewport::from_panel(
            response.rect,
            self.voronoi_lattice.bounds,
            self.voronoi_zoom,
        );

        // Resolve the cell under the pointer up front so the handler bodies
        // can call `&mut self` methods without aliasing.
        let cell_under = response
            .interact_pointer_pos()
            .and_then(|p| self.voronoi_lattice.cell_at(vp.screen_to_lattice(p)));
        let clicked_coord = response.clicked().then_some(cell_under).flatten();
        let doubled = response.double_clicked();

        // Add-seed click capture runs before formula-mode, marquee, and
        // selection so clicking anywhere inside the Voronoi bounds places a
        // seed cleanly without widget/handle interference (Plan Critic C-003).
        if add_seed_active && response.clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                let local = vp.screen_to_lattice(p);
                self.add_voronoi_seed_at([local.x, local.y]);
            }
        }

        // Formula-mode dispatch — when not in add-seed mode and editing `=...`,
        // route click/drag through `formula_mode::dispatch` so click inserts
        // `V(n)` and drag extends `V(a):V(b)`.
        let in_formula = !add_seed_active
            && self
                .edit
                .as_ref()
                .is_some_and(|e| formula_mode::is_formula_buffer(&e.buffer));
        let formula_event = if in_formula {
            formula_mode::event_from_response(
                response.clicked(),
                response.drag_started(),
                response.dragged(),
                response.drag_stopped(),
                cell_under,
            )
        } else {
            formula_mode::Event::Idle
        };
        let formula_consumed_click = in_formula
            && matches!(
                formula_event,
                formula_mode::Event::Clicked(_)
                    | formula_mode::Event::DragStarted(_)
                    | formula_mode::Event::Dragged(_)
            );
        if in_formula {
            if let Some(edit) = self.edit.as_mut() {
                let (new_drag, new_hl) = formula_mode::dispatch(
                    &mut edit.buffer,
                    &mut edit.fresh,
                    self.voronoi.formula_drag,
                    formula_event,
                    voronoi_address,
                );
                self.voronoi.formula_drag = new_drag;
                if let Some(h) = new_hl {
                    self.voronoi.formula_highlight = Some(h);
                }
            }
        }

        // Marquee drag (T-006A/B) — suppressed in formula mode and add-seed mode.
        const SEED_HANDLE_RADIUS: f32 = 5.0;
        if !in_formula && !add_seed_active {
            if response.drag_started() {
                if let Some(p) = response.interact_pointer_pos() {
                    let on_handle = (0..self.voronoi_lattice.len() as u32).any(|i| {
                        let c = self.voronoi_lattice.centroid(VoronoiCoord(i));
                        vp.lattice_to_screen(c).distance(p) <= SEED_HANDLE_RADIUS
                    });
                    if !on_handle {
                        self.voronoi_marquee_start = Some(p);
                    }
                }
            }
            if response.dragged() {
                if let (Some(start), Some(current)) =
                    (self.voronoi_marquee_start, response.interact_pointer_pos())
                {
                    let rect = egui::Rect::from_two_pos(start, current);
                    let hits = cells_in_screen_rect_vp(&self.voronoi_lattice, rect, vp);
                    self.voronoi.selection.extra.clear();
                    self.voronoi.selection.extra.extend(hits);
                }
            }
            if response.drag_stopped() {
                self.voronoi_marquee_start = None;
            }
        }

        let clicked_is_widget = clicked_coord.is_some_and(|c| self.voronoi_widgets.is_widget(c));
        if !add_seed_active {
            if let Some(coord) = clicked_coord {
                if !clicked_is_widget && !formula_consumed_click {
                    self.commit_edit();
                    self.voronoi.selection.collapse_to(coord);
                    self.voronoi_visit_history.clear();
                    if doubled {
                        let buffer = self.voronoi_cell_source(coord);
                        self.edit = Some(EditState {
                            buffer,
                            fresh: true,
                        });
                    }
                }
            }
        }

        // Right-click captures the exact canvas lattice point and hit cell
        // for context-menu seed actions (Plan Critic C-003).
        if response.secondary_clicked() {
            self.voronoi_context_cell = cell_under;
            self.voronoi_context_pos = response.interact_pointer_pos().map(|p| {
                let local = vp.screen_to_lattice(p);
                [local.x, local.y]
            });
            if let Some(coord) = cell_under {
                if !self.voronoi.selection.contains(coord) {
                    self.commit_edit();
                    self.voronoi.selection.collapse_to(coord);
                    self.voronoi_visit_history.clear();
                }
            }
        }
        response.context_menu(|ui| {
            if ui.button("Copy").clicked() {
                self.copy_selection(ui.ctx());
                ui.close();
            }
            if ui.button("Cut").clicked() {
                self.cut_selection(ui.ctx());
                ui.close();
            }
            if ui.button("Paste").clicked() {
                self.paste(PasteMode::Normal);
                ui.close();
            }
            if ui.button("Paste values").clicked() {
                self.paste(PasteMode::ValuesOnly);
                ui.close();
            }
            if ui.button("Clear").clicked() {
                self.clear_active();
                ui.close();
            }
            ui.separator();
            if ui.button("Edit note…").clicked() {
                self.open_note(CellId::Voronoi(self.voronoi.selection.cursor));
                ui.close();
            }
            ui.separator();
            if ui
                .add_enabled(
                    !frozen && self.voronoi_context_pos.is_some(),
                    egui::Button::new("Add seed here"),
                )
                .clicked()
            {
                if let Some(pos) = self.voronoi_context_pos {
                    self.add_voronoi_seed_at(pos);
                }
                ui.close();
            }
            let del_label = match self.voronoi_context_cell {
                Some(c) => format!("Delete seed {}", voronoi_address(c)),
                None => "Delete seed".to_string(),
            };
            let can_del =
                !frozen && self.voronoi_context_cell.is_some() && self.voronoi_lattice.len() > 1;
            if ui
                .add_enabled(can_del, egui::Button::new(del_label))
                .clicked()
            {
                if let Some(c) = self.voronoi_context_cell {
                    self.delete_voronoi_seed(c.0);
                }
                ui.close();
            }
            if ui
                .add_enabled(!frozen, egui::Button::new("Edit bounds…"))
                .clicked()
            {
                self.open_voronoi_bounds_dialog();
                ui.close();
            }
        });

        // Hover tooltips for errors / notes.
        if let Some(p) = response.hover_pos() {
            let local = vp.screen_to_lattice(p);
            if let Some(coord) = self.voronoi_lattice.cell_at(local) {
                if let CellValue::Error(e) = self.voronoi_cell_value(coord) {
                    let detail = error_detail(&e);
                    egui::Tooltip::always_open(
                        ui.ctx().clone(),
                        ui.layer_id(),
                        egui::Id::unique("voronoi_error_tooltip"),
                        egui::PopupAnchor::Pointer,
                    )
                    .show(|ui| {
                        ui.label(detail);
                    });
                } else if self.voronoi_notes.has(coord) {
                    let note = self.voronoi_notes.get(coord).to_string();
                    egui::Tooltip::always_open(
                        ui.ctx().clone(),
                        ui.layer_id(),
                        egui::Id::unique("voronoi_note_tooltip"),
                        egui::PopupAnchor::Pointer,
                    )
                    .show(|ui| {
                        ui.label(note);
                    });
                }
            }
        }

        // First pass — fill + outline every Voronoi cell and draw bounding box.
        let stroke =
            egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color);
        let palette: [egui::Color32; 8] = [
            egui::Color32::from_rgb(232, 213, 196),
            egui::Color32::from_rgb(196, 222, 232),
            egui::Color32::from_rgb(207, 232, 196),
            egui::Color32::from_rgb(232, 196, 213),
            egui::Color32::from_rgb(213, 196, 232),
            egui::Color32::from_rgb(232, 230, 196),
            egui::Color32::from_rgb(196, 232, 222),
            egui::Color32::from_rgb(220, 220, 230),
        ];
        for i in 0..self.voronoi_lattice.len() as u32 {
            let coord = VoronoiCoord(i);
            let verts = self.voronoi_lattice.vertices(coord);
            if verts.is_empty() {
                continue;
            }
            let pts: Vec<egui::Pos2> = verts.iter().map(|&v| vp.lattice_to_screen(v)).collect();
            let fmt = self.voronoi_effective_format(coord);
            let fill = fmt.fill.unwrap_or(palette[(i as usize) % palette.len()]);
            painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
        }
        painter.rect_stroke(
            vp.bounds_screen_rect(self.voronoi_lattice.bounds),
            0.0,
            egui::Stroke::new(1.5_f32, ui.visuals().widgets.inactive.bg_stroke.color),
            egui::StrokeKind::Outside,
        );

        // Second pass — formatted value text at each cell centroid.
        let fg = ui.visuals().text_color();
        for i in 0..self.voronoi_lattice.len() as u32 {
            let coord = VoronoiCoord(i);
            if !add_seed_active && self.voronoi_widgets.is_widget(coord) {
                continue;
            }
            let centroid = self.voronoi_lattice.centroid(coord);
            let pos = vp.lattice_to_screen(centroid);
            let text = self.voronoi_cell_text(coord);
            if text.is_empty() {
                continue;
            }
            let fmt = self.voronoi_effective_format(coord);
            let value = self.voronoi_cell_value(coord);
            let is_negative = match value {
                CellValue::Number(n) => n < 0.0,
                CellValue::Integer(n) => n < 0,
                _ => false,
            };
            let color = format::effective_text_color(&fmt, is_negative, fg);
            let mut job = egui::text::LayoutJob::default();
            job.append(
                &text,
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::proportional(fmt.font_size.points()),
                    color,
                    italics: fmt.italic,
                    ..Default::default()
                },
            );
            let galley = painter.layout_job(job);
            let size = galley.size();
            let top_left = egui::pos2(pos.x - size.x / 2.0, pos.y - size.y / 2.0);
            painter.galley(top_left, galley.clone(), color);
            if fmt.bold {
                painter.galley(top_left + egui::vec2(0.55, 0.0), galley, color);
            }
            draw_text_decorations(
                &painter,
                egui::Rect::from_min_size(top_left, size),
                &fmt,
                color,
            );
        }

        // Note marker dots.
        for i in 0..self.voronoi_lattice.len() as u32 {
            let coord = VoronoiCoord(i);
            if self.voronoi_notes.has(coord) {
                let centroid = self.voronoi_lattice.centroid(coord);
                let dot = vp.lattice_to_screen(centroid) + egui::vec2(0.0, -16.0);
                painter.circle_filled(dot, 3.0, egui::Color32::from_rgb(220, 90, 70));
            }
        }

        // Third pass — selection strokes.
        let sel_stroke = egui::Stroke::new(2.5_f32, egui::Color32::from_rgb(70, 120, 220));
        for coord in self.voronoi.selection.cells() {
            let verts = self.voronoi_lattice.vertices(coord);
            if verts.is_empty() {
                continue;
            }
            let mut pts: Vec<egui::Pos2> = verts.iter().map(|&v| vp.lattice_to_screen(v)).collect();
            if let Some(&first) = pts.first() {
                pts.push(first);
            }
            painter.add(egui::Shape::line(pts, sel_stroke));
        }

        // Cut marquee — dashed outline.
        if let Some(cut_cells) = self.clipboard.cut_voronoi_cells() {
            let dash = egui::Stroke::new(1.5_f32, sel_stroke.color);
            for &coord in cut_cells {
                let verts = self.voronoi_lattice.vertices(coord);
                if verts.is_empty() {
                    continue;
                }
                let mut loop_pts: Vec<egui::Pos2> =
                    verts.iter().map(|&v| vp.lattice_to_screen(v)).collect();
                if let Some(&first) = loop_pts.first() {
                    loop_pts.push(first);
                }
                painter.extend(egui::Shape::dashed_line(&loop_pts, dash, 4.0, 3.0));
            }
        }

        // Translucent marquee rect while dragging.
        if let (Some(start), Some(current)) =
            (self.voronoi_marquee_start, response.interact_pointer_pos())
        {
            if response.dragged() {
                let rect = egui::Rect::from_two_pos(start, current);
                painter.rect_filled(
                    rect,
                    0.0,
                    egui::Color32::from_rgba_premultiplied(70, 120, 220, 30),
                );
                painter.rect_stroke(
                    rect,
                    0.0,
                    egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(70, 120, 220)),
                    egui::StrokeKind::Inside,
                );
            }
        }

        // Widget pass — suppressed while add-seed mode is armed so widgets don't steal clicks.
        if !self.voronoi_widgets.is_empty() && !add_seed_active {
            let editing_coord = self.edit.as_ref().map(|_| self.voronoi.selection.cursor);
            let widget_cursor = response.hover_pos();
            let mut vor_edits: Vec<(VoronoiCoord, Option<String>)> = Vec::new();
            for (coord, kind) in self
                .voronoi_widgets
                .iter()
                .map(|(c, k)| (*c, *k))
                .collect::<Vec<_>>()
            {
                if editing_coord == Some(coord) {
                    continue;
                }
                let centroid = self.voronoi_lattice.centroid(coord);
                let centroid_screen = vp.lattice_to_screen(centroid);
                let handle_visible = !frozen
                    && match widget_cursor {
                        Some(c) => fade_alpha((centroid_screen - c).length()) > 0,
                        None => false,
                    };
                let lattice_center = if handle_visible {
                    pop_out_widget_center_scaled(
                        centroid,
                        WIDGET_POP_OUT_OFFSET,
                        vp.scale,
                        coord,
                        |p| self.voronoi_lattice.cell_at(p),
                    )
                } else {
                    centroid
                };
                let center = vp.lattice_to_screen(lattice_center);
                let rect = egui::Rect::from_center_size(center, egui::vec2(120.0, 24.0));
                let addr = voronoi_address(coord);
                match kind {
                    widget::WidgetKind::Button => {
                        let label = self
                            .engine
                            .get_cell(self.voronoi.sheet_id, &addr)
                            .and_then(|s| s.source)
                            .unwrap_or_else(|| "Click".to_string());
                        if ui.put(rect, egui::Button::new(label.clone())).clicked() {
                            vor_edits.push((coord, Some(label)));
                        }
                    }
                    widget::WidgetKind::Toggle => {
                        let value = self
                            .engine
                            .get_cell(self.voronoi.sheet_id, &addr)
                            .map(|s| s.value)
                            .unwrap_or(CellValue::Empty);
                        let mut checked = widget::bool_state(&value);
                        if ui
                            .put(rect, egui::Checkbox::new(&mut checked, ""))
                            .changed()
                        {
                            vor_edits.push((coord, Some(widget::bool_source(checked).to_string())));
                        }
                    }
                    widget::WidgetKind::Slider { .. } | widget::WidgetKind::ProgressBar { .. } => {}
                }
            }
            for (coord, source) in vor_edits {
                let _ = self.engine.set_cell(
                    self.voronoi.sheet_id,
                    &voronoi_address(coord),
                    source.as_deref(),
                );
            }
        }

        // Seed-handle pass — hidden/disabled when frozen or add-seed mode is armed.
        if !frozen && !add_seed_active {
            let seeds: Vec<[f32; 2]> = self
                .voronoi_lattice
                .seeds
                .iter()
                .map(|s| [s.x, s.y])
                .collect();
            let bounds = [
                self.voronoi_lattice.bounds.min.x,
                self.voronoi_lattice.bounds.min.y,
                self.voronoi_lattice.bounds.max.x,
                self.voronoi_lattice.bounds.max.y,
            ];
            let radius = 5.0;
            let seeds_screen: Vec<egui::Pos2> = seeds
                .iter()
                .map(|s| vp.lattice_to_screen(Point2::new(s[0], s[1])))
                .collect();
            let handle_responses: Vec<egui::Response> = seeds_screen
                .iter()
                .enumerate()
                .map(|(i, &center)| {
                    let handle_rect = egui::Rect::from_center_size(
                        center,
                        egui::vec2(2.0 * radius, 2.0 * radius),
                    );
                    ui.interact(
                        handle_rect,
                        ui.scope_id().with(("vor_seed", i)),
                        egui::Sense::drag(),
                    )
                })
                .collect();
            let dragging_index = handle_responses.iter().position(|r| r.dragged());
            let cursor_pos = response.hover_pos();
            let alphas = seed_handle_alphas(cursor_pos, &seeds_screen, dragging_index);

            let mut pending_drag: Option<(usize, [f32; 2])> = None;
            for (i, center) in seeds_screen.iter().copied().enumerate() {
                let alpha = alphas[i];
                if alpha > 0 {
                    let fill = if Some(i) == dragging_index {
                        egui::Color32::from_rgba_premultiplied(70, 120, 220, alpha)
                    } else {
                        egui::Color32::from_rgba_premultiplied(40, 40, 50, alpha)
                    };
                    painter.circle(
                        center,
                        radius,
                        fill,
                        egui::Stroke::new(
                            1.5_f32,
                            egui::Color32::from_rgba_premultiplied(255, 255, 255, alpha),
                        ),
                    );
                }
                let resp = &handle_responses[i];
                if resp.dragged() {
                    let d = resp.drag_delta();
                    if d != egui::Vec2::ZERO {
                        pending_drag = Some((i, [d.x, d.y]));
                    }
                }
            }
            if let Some((i, delta)) = pending_drag {
                let moved = apply_seed_drag_scaled(&seeds, i, delta, bounds, vp.scale);
                if self
                    .engine
                    .set_voronoi_seeds(self.voronoi.sheet_id, moved)
                    .is_ok()
                {
                    self.voronoi_lattice =
                        synced_voronoi_lattice(&self.engine, self.voronoi.sheet_id);
                    self.mark_dirty();
                }
            }
        }

        // In-cell edit overlay — centred on the selected cell's projected centroid.
        if let Some(edit) = &mut self.edit {
            let centroid = self.voronoi_lattice.centroid(self.voronoi.selection.cursor);
            let center = vp.lattice_to_screen(centroid);
            let rect = egui::Rect::from_center_size(center, egui::vec2(160.0, 24.0));
            let response = ui.put(
                rect,
                egui::TextEdit::singleline(&mut edit.buffer).font(egui::TextStyle::Monospace),
            );
            if std::mem::take(&mut edit.fresh) {
                response.request_focus();
                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), response.id) {
                    let end = egui::text::CCursor::new(edit.buffer.chars().count());
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(end)));
                    egui::TextEdit::store_state(ui.ctx(), response.id, state);
                }
            }
        }
    }
}
