# Sprint 17 Build Plan

## Intents
- [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md) — state: `planned`; acceptance criteria covered: AC-1 (`WorkbookEngine` `add_voronoi_seed`, `remove_voronoi_seed` with cell compaction + formula `V(n)`/`V(a):V(b)` remapping + `REF_DELETED`, `set_voronoi_bounds` with safe clamping, atomic validation-before-mutation, sheet-scoped native cleanup + volatile evaluation, and `.crbd` v2 persistence), AC-2 (zoom-aware `VoronoiViewport`, safe `apply_seed_drag_scaled`, `pop_out_widget_center_scaled`, `cells_in_screen_rect_vp`, `remap_voronoi_ui_on_delete`, and `VoronoiBoundsDraft` unit tests), AC-3 (contextual Voronoi ribbon group, `Ctrl + scroll` & button zoom, Voronoi bounds dialog, context menu actions, full `VoronoiViewport` projection, freeze locks, native + `wasm32` `-D warnings`, `<= 1,000` lines/file, `0` `allow`s).

## Schema Tree
- Sprint 17: Voronoi editing completeness (`INT-0007`)
  - Engine layer: seed add/remove, formula reference remapping & bounds editing
    - T-001: Implement `WorkbookEngine::{add_voronoi_seed, remove_voronoi_seed, set_voronoi_bounds}`, shared `apply_voronoi_config`, and `remap_voronoi_formula_refs` with unit and `.crbd` persistence tests
  - UI helper layer: viewport zoom projection, safe drag clamp, bounds draft & delete remap
    - T-002: Implement `VoronoiViewport`, safe `apply_seed_drag` / `apply_seed_drag_scaled`, `pop_out_widget_center_scaled`, `cells_in_screen_rect_vp`, `remap_voronoi_ui_on_delete`, and `VoronoiBoundsDraft` with unit tests in `voronoi_helpers.rs`
  - UI command & dialog layer: contextual ribbon, bounds window & app state wiring
    - T-003: Wire `VoronoiRibbonState` + Voronoi ribbon controls, `Voronoi bounds` dialog, add-seed banner, and seed/bounds/zoom command handlers in `ribbon.rs` and `apps/carbide-ui/src/app/{mod,demos,commands,dialogs}.rs`
  - UI render & persistence polish: full `VoronoiViewport` rendering & context menu
    - T-004: Render Voronoi bounds frame, zoom-aware cells/handles/widgets/marquee/overlay, click-to-place add-seed, and right-click Voronoi actions in `render_voronoi.rs` and reset transient Voronoi dialogs in `io.rs`

## Architecture & Invariants (Incorporating Plan Critic `C-001`–`C-005`)
- **`.crbd` v2 & MSRV preservation:** `.crbd` `FORMAT_VERSION` remains `2`; root MSRV stays `"1.89"`, UI MSRV stays `"1.95"`, with zero new crate dependencies.
- **Engine atomic validation & sibling isolation (`C-001`, `C-004`):** `add_voronoi_seed`, `remove_voronoi_seed`, and `set_voronoi_bounds` explicitly check finite coordinates inside `cfg.bounds` (`add_voronoi_seed` cannot rely solely on `to_lattice()`), validate geometry BEFORE mutating `sheet.cells` or `lattice_config`, clear `self.native` entries for `sheet`, rebuild DAG/volatile state, and evaluate + return changed `Vec<CellRef>` scoped to `sheet` so sibling sheets (e.g., Hex `=RANDBETWEEN(1,6)`) stay untouched.
- **Formula reference compaction on seed delete (`C-004`):** `remove_voronoi_seed` removes `V(index)`, rekeys `V(i)` (`i > index`) to `V(i - 1)`, rewrites surviving `=`-formulas via `remap_voronoi_formula_refs` (handling `""` escaped quotes, case-insensitive `V( 2 )` whitespace, reversed `V(a):V(b)` ranges, rejecting prefixed/dotted identifiers such as `MYV(2)` and `A.V(2)`, shrinking/shifting ranges atomically so mixed deleted ranges never emit `REF_DELETED:V(1)`, and rewriting deleted `V(index)` / self-range `V(index):V(index)` to `REF_DELETED` -> `#REF!`).
- **Panic-free narrow-bounds clamping & viewport zoom parity (`C-005`):** Both `set_voronoi_bounds` and `apply_seed_drag` cap drag inset at `<= 25%` (`apply_seed_drag`) or `<= 10%` (`set_voronoi_bounds`) of each axis span so `f32::clamp` never panics on small custom bounds; `VoronoiViewport::from_panel` clamps `scale` to a positive floor (`>= 1e-4`) even on zero-area panels; `draw_voronoi_grid` maps every pointer, polygon, text, note dot, handle, widget pop-out, marquee, and edit overlay coordinate consistently through `VoronoiViewport`.
- **UI selection, freeze & context-menu correctness (`C-002`, `C-003`):** On seed deletion and `.crbd` open (`rebind_sheet_ids`), `CarbideApp` collapses/clamps `self.voronoi.selection` (clearing `Selection.extra`, resetting `anchor`, clearing `voronoi_visit_history` and `voronoi_marquee_start`) so OOR indices can never linger. In `draw_voronoi_grid`, `voronoi_context_cell` + `voronoi_context_pos` are captured at `response.secondary_clicked()`, and while `voronoi_add_seed_mode` is armed, widget interaction, seed-handle `ui.interact`, marquee drag, cell select, and formula-mode dispatch are suppressed so clicks inside bounds place a seed cleanly without widget/handle interception.
- **Module & lint hygiene (`INT-0002`, `C-005`):** Every `.rs` file under `apps/carbide-ui/src/app/` stays `<= 1,000` lines, zero `#![allow(...)]`/`#[allow(...)]` attributes, and `-D warnings` clean on native and `wasm32-unknown-unknown`.

## Execution Sequence

### T-001 (sprint 17): Implement `WorkbookEngine` Voronoi seed add/remove, formula remapping, and bounds editing
- **Intent:** [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md)
- **Touches:** `crates/carbide-formula/src/engine.rs`, `crates/carbide-formula/tests/persistence.rs`
- **Depends on:** (none)
- **Acceptance criterion:** AC-1 (`add_voronoi_seed`, `remove_voronoi_seed`, `set_voronoi_bounds`, atomic validation, sheet-scoped volatile/native safety, `.crbd` v2 round-trip).
- **Success criterion (EARS):**
  - **WHEN** `add_voronoi_seed(sheet, pos)` receives a finite in-bounds non-coincident position on a Voronoi sheet, **THEN** it **SHALL** append the seed, return `VoronoiCoord((n - 1) as u32)`, rebuild the DAG/volatile state, invalidate `self.native` for `sheet`, and recompute neighbor-dependent cells without mutating sibling sheets; **WHEN** `pos` is out of bounds, non-finite, or coincident (`< 1e-6`), **THEN** it **SHALL** return `Err(SetCellError::BadLatticeConfig(_))` with workbook state unchanged.
  - **WHEN** `remove_voronoi_seed(sheet, index)` removes a valid seed when `len > 1`, **THEN** it **SHALL** compact `Sheet.cells` keys above `index` (`i - 1`), remap surviving `V(n)` and `V(a):V(b)` formula refs (`> index` shifted down, `== index` replaced by `REF_DELETED` producing `#REF!` permanently across later additions, skipping string literals and prefixed identifiers), clear stale `self.native` entries for `sheet`, rebuild DAG, and recompute sheet dependents; **WHEN** `index` is out of range or `len <= 1`, **THEN** it **SHALL** return `Err` without mutating cells or config.
  - **WHEN** `set_voronoi_bounds(sheet, bounds)` receives finite non-degenerate `[min_x, min_y, max_x, max_y]`, **THEN** it **SHALL** clamp out-of-bounds seeds cleanly inside the new bounds (preserving in-bounds seeds), reject coincident collapse before mutation, recompute sheet dependents, and preserve the new bounds and seeds across `.crbd` v2 `save_bytes`/`open_bytes`.
- **Notes:** Verify default workspace + `--features native` (including a native cache invalidation test on seed deletion) + `--features python` all pass with zero warnings.

### T-002 (sprint 17): Add zoom-aware `VoronoiViewport`, safe drag clamping, scaled pop-out, bounds draft, and UI remap helpers
- **Intent:** [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md)
- **Touches:** `apps/carbide-ui/src/app/voronoi_helpers.rs`
- **Depends on:** T-001
- **Acceptance criterion:** AC-2 (zoom-aware viewport math, panic-free clamp, scaled pop-out, UI state remapping, bounds validation draft).
- **Success criterion (EARS):**
  - **WHEN** `VoronoiViewport::from_panel(panel_rect, bounds, user_zoom)` computes fit + user zoom projection, **THEN** `screen_to_lattice(lattice_to_screen(p))` **SHALL** round-trip any point `p` within floating-point tolerance (`1e-3`), center asymmetric bounds cleanly at `panel_rect.center()`, and map screen deltas accurately to lattice deltas via `1 / scale`.
  - **WHEN** `apply_seed_drag_scaled`, `pop_out_widget_center_scaled`, `cells_in_screen_rect_vp`, `remap_voronoi_ui_on_delete`, and `VoronoiBoundsDraft::parse` run in unit tests (including narrow bounds `[0.0, 0.0, 4.0, 4.0]`, zoom `0.5x`/`2.0x`, deleted middle seed across `FormatMap`/`Widgets`/`NoteMap`, and invalid/inverted bounds strings), **THEN** all operations **SHALL** succeed without panicking, preserve existing helper signatures in `app/tests.rs`, and pass all assertions.
- **Notes:** Keep existing `apply_seed_drag`, `pop_out_widget_center`, and `cells_in_screen_rect` intact so existing tests in `app/tests.rs` continue compiling unchanged.

### T-003 (sprint 17): Wire Voronoi ribbon controls, bounds dialog, and `CarbideApp` seed/bounds/zoom commands
- **Intent:** [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md)
- **Touches:** `apps/carbide-ui/src/ribbon.rs`, `apps/carbide-ui/src/app/mod.rs`, `apps/carbide-ui/src/app/demos.rs`, `apps/carbide-ui/src/app/commands.rs`, `apps/carbide-ui/src/app/dialogs.rs`
- **Depends on:** T-002
- **Acceptance criterion:** AC-3 (contextual ribbon controls, bounds editor dialog, freeze locks, Escape disarm, UI/transient state synchronization).
- **Success criterion (EARS):**
  - **WHEN** `ActiveSheet::Voronoi` is displayed, **THEN** the contextual `Voronoi` ribbon group **SHALL** surface `+ Seed`, `Delete`, `Bounds…`, `Freeze Seeds`/`Unfreeze`, and `−`/`%`/`+` zoom controls (disabled appropriately when `frozen == true` or `seeds.len() <= 1`), while `fit_count` tests continue passing unchanged.
  - **WHEN** the user triggers add-seed, delete-seed, edit-bounds, zoom (`RibbonAction::VoronoiZoom*`), or freeze toggle, **THEN** `CarbideApp` **SHALL** sync `voronoi_lattice`, compact `voronoi.formats`/`voronoi_widgets`/`voronoi_notes`, collapse `self.voronoi.selection` to a valid clamped `VoronoiCoord` (clearing `Selection.extra`, resetting `anchor`, clearing `voronoi_visit_history` and `voronoi_marquee_start`, and clamping in `rebind_sheet_ids` too per `C-002`), clear stale edit/history/formula/note/cut state, refresh Find if open, disarm add-seed mode on Escape or Freeze, call `mark_dirty()`, and surface validation errors inline in `Voronoi bounds` or non-fatally in the UI banner.
- **Notes:** Use `ribbon::VoronoiRibbonState` struct so `ribbon::ribbon` stays within Clippy's argument-count limit without `#[allow(clippy::too_many_arguments)]`; keep `RibbonAction::VoronoiZoom{In,Out,Reset}` separate from global `RibbonAction::{ZoomIn,ZoomOut,ResetZoom}` (`C-005`).

### T-004 (sprint 17): Project Voronoi rendering & interactions through `VoronoiViewport`, add bounds frame & context menu
- **Intent:** [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md)
- **Touches:** `apps/carbide-ui/src/app/render_voronoi.rs`, `apps/carbide-ui/src/app/io.rs`, `apps/carbide-ui/src/app/mod.rs`
- **Depends on:** T-003
- **Acceptance criterion:** AC-3 (zoom-aware Voronoi rendering, click-to-place add-seed, exact right-click context actions, native + `wasm32` clean, module hygiene).
- **Success criterion (EARS):**
  - **WHEN** `draw_voronoi_grid` renders the Voronoi sheet (at any panel size, custom bounds, or zoom factor `0.25x..=4.0x`, including `Ctrl + scroll`), **THEN** pointer hit-testing, bounding-box border, cell polygons, text centroids, note dots, selection/cut outlines, marquee drag (`cells_in_screen_rect_vp`), widget placement + `pop_out_widget_center_scaled`, seed-handle positions + `apply_seed_drag_scaled`, and in-cell `TextEdit` overlay **SHALL** all transform consistently through `VoronoiViewport`.
  - **WHEN** add-seed mode is armed or the user right-clicks on the Voronoi canvas (`Add seed here`, `Delete seed V(k)`, `Edit bounds…`), **THEN** add-seed mode **SHALL** suppress widget, seed-handle, marquee, select, and formula-mode click/drag handling so clicking inside bounds places a seed cleanly at `screen_to_lattice(p)` (suppressed cleanly when `frozen`), `"Delete seed V(k)"` **SHALL** target the exact right-clicked cell (`voronoi_context_cell`, disabled outside bounds or when `len <= 1` or `frozen`), and `rebind_sheet_ids` **SHALL** clamp `self.voronoi.selection` and reset stale Voronoi add-seed/bounds dialog state on `.crbd` open (`C-002`, `C-003`).
  - **WHEN** full native + `wasm32-unknown-unknown` `fmt`/`clippy -D warnings`/`test`/`build`, line-bound checks (`apps/carbide-ui/src/app/*.rs` `<= 1,000`), and zero-allow checks run, **THEN** all checks **SHALL** pass with zero warnings.
- **Notes:** Capture both `voronoi_context_pos: Option<[f32; 2]>` and `voronoi_context_cell: Option<VoronoiCoord>` when `response.secondary_clicked()` fires so menu items never drift onto `selection.cursor` or onto the menu click location.
