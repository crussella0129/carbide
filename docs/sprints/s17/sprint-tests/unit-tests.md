# Sprint 17 Unit Tests

## Scope
- `verify_engine_voronoi_editing` (unit subset in `crates/carbide-formula/src/engine.rs`, `T-001`)
- `verify_ui_voronoi_helpers` (`apps/carbide-ui`, `T-002`–`T-004`)

## Execution & Results (verified commit `cb60390adda499a7922e51059c1ae33701b2dfd3`)
1. **Engine Voronoi seed & bounds unit tests (`crates/carbide-formula/src/engine.rs`):**
   - `cargo test -p carbide-formula --lib` — **178 passed, 0 failed** (including 4 new unit tests in `engine::tests`):
     - `add_voronoi_seed_appends_recomputes_and_validates` — verifies appending `V(n)`, recomputing `=SUM(NEIGHBORS(V(0)))`, and atomic rejection of out-of-bounds, non-finite (`NaN`), and coincident positions (`Err(SetCellError::BadLatticeConfig(_))`).
     - `remap_voronoi_formula_refs_handles_edge_cases` — verifies literal non-`=` pass-through, case-insensitive `V(n)` with inner whitespace (`V( 3 )`), `V(a):V(b)` ranges including reversed `V(4):V(2)` and self-range `V(2):V(2)` -> `REF_DELETED`, skipping `MYV(2)`/`A.V(2)`, and preserving escaped string literals `"keep ""V(1)"""`.
     - `remove_voronoi_seed_compacts_remaps_and_invalidates_deleted_refs` — verifies key compaction for `i > index`, permanent `CellError::Ref` across subsequent `add_voronoi_seed`, out-of-range error (`Err(SetCellError::BadAddress(_))`), and refusal to delete the last remaining seed (`Err(SetCellError::BadLatticeConfig(_))`).
     - `set_voronoi_bounds_clamps_out_of_bounds_and_rejects_degenerate` — verifies bounds resizing preserves in-bounds seeds, clamps out-of-bounds seeds cleanly inside the new bounds, preserves `frozen`, and rejects degenerate/coincident-collapse bounds atomically.
2. **UI Voronoi helper & crate unit tests (`apps/carbide-ui`):**
   - `cargo fmt --manifest-path apps/carbide-ui/Cargo.toml -- --check` — **PASS** (exit 0)
   - `cargo clippy --manifest-path apps/carbide-ui/Cargo.toml --all-targets -- -D warnings` — **PASS** (exit 0, 0 warnings)
   - `cargo test --manifest-path apps/carbide-ui/Cargo.toml` — **324 passed, 0 failed** (including 6 new headless unit tests in `apps/carbide-ui/src/app/voronoi_helpers.rs` alongside existing `app::tests` and `ribbon::tests::fit_count_tightens_overflow_at_common_window_widths`):
     - `app::voronoi_helpers::tests::voronoi_viewport_round_trips_and_guards_zero_area` — verifies `VoronoiViewport::from_panel`, `lattice_to_screen`, `screen_to_lattice`, `screen_delta_to_lattice`, and `bounds_screen_rect` across asymmetric bounds, `0.5x`/`1.0x`/`2.0x` zoom, and zero-area panel `scale >= 1e-4` floor.
     - `app::voronoi_helpers::tests::apply_seed_drag_scaled_and_narrow_bounds_clamp` — verifies `2.0x` zoom drag scaling and panic-free narrow-bounds clamping (`[0.0, 0.0, 4.0, 4.0]`).
     - `app::voronoi_helpers::tests::pop_out_widget_center_scaled_scales_offset_by_zoom` — verifies scaled widget pop-out divides screen offset by `scale`.
     - `app::voronoi_helpers::tests::cells_in_screen_rect_vp_selects_under_asymmetric_bounds_and_zoom` — verifies viewport-projected marquee cell hit-testing.
     - `app::voronoi_helpers::tests::remap_voronoi_ui_on_delete_compacts_formats_widgets_and_notes` — verifies `FormatMap<VoronoiCoord>`, `Widgets<VoronoiCoord>`, and `NoteMap<VoronoiCoord>` compaction across deletion (selection/history collapse in `commands.rs` and `rebind_sheet_ids` cursor clamping in `io.rs` operate on `CarbideApp` state verified via `cargo clippy`/`check` and existing `Selection::collapse_to` unit tests in `selection.rs`).
     - `app::voronoi_helpers::tests::voronoi_bounds_draft_parses_and_rejects_invalid` — verifies valid bounds parsing and rejection of inverted, non-finite, and non-numeric inputs.
   - Module line bounds (`wc -l apps/carbide-ui/src/app/*.rs`): max **819 lines** (`commands.rs` = 819, `tests.rs` = 819, `voronoi_helpers.rs` = 687, `render_voronoi.rs` = 592; all 15 files `<= 1,000`).
   - Zero lint suppressions (`! grep -rnE '#!?\[allow\(' apps/carbide-ui/src/app/`): **0 matches**.
