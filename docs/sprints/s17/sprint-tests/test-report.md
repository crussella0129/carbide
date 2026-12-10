# Sprint 17 Test Report

## Summary
- **Overall verdict:** PASS (all default workspace + `--features native` + `--features python` + UI native + `wasm32-unknown-unknown` builds, clippy `-D warnings`, unit/integration tests, MSRV alignment, and **6/6 GitHub Actions CI jobs `success`** on run [#48596200552](https://github.com/crussella0129/carbide/actions/runs/48596200552)).
- **Intent verified:** [INT-0007 — Voronoi editing completeness](../../../intents/INT-0007-voronoi-editing-completeness.md).
- **Verified commit:** `cb60390adda499a7922e51059c1ae33701b2dfd3` on `dev` (incorporating `T-001` `767baec`, `T-002` `04b342d`, `T-003` `9aa9997`, and `T-004` `0d4b30e`).

## Acceptance Criteria Traceability
| Acceptance Criterion | Status | Evidence |
|----------------------|--------|----------|
| AC-1: `WorkbookEngine` supports `add_voronoi_seed`, `remove_voronoi_seed`, and `set_voronoi_bounds` with formula remapping, native/volatile/sibling isolation, and `.crbd` v2 persistence | PASS | `crates/carbide-formula/src/engine.rs` implements `add_voronoi_seed` (finite + in-bounds checks), `remove_voronoi_seed` (compaction + `remap_voronoi_formula_refs` + `REF_DELETED` -> `#REF!`), `set_voronoi_bounds` (safe narrow-bounds clamping), and shared `apply_voronoi_config` (atomic validation before mutation, sheet-scoped `self.native` retention, sheet-scoped volatile pass); 348/348 workspace, 243/243 `--features native` (11/11 `persistence.rs`), and 251/251 `--features python` tests pass; [unit-tests.md](unit-tests.md), [integration-tests.md](integration-tests.md) |
| AC-2: Pure zoom-aware `VoronoiViewport`, safe drag clamping, scaled pop-out, bounds draft, and UI delete remapping helpers | PASS | `apps/carbide-ui/src/app/voronoi_helpers.rs` implements `VoronoiViewport` (zero-area `scale >= 1e-4` floor), narrow-bounds safe `apply_seed_drag` & `apply_seed_drag_scaled`, `pop_out_widget_center_scaled`, `cells_in_screen_rect_vp`, `remap_voronoi_ui_on_delete`, and `VoronoiBoundsDraft`; 6 new headless tests passing inside 324/324 UI tests; [unit-tests.md](unit-tests.md) |
| AC-3: `apps/carbide-ui` contextual Voronoi ribbon, zoom, bounds dialog, click-to-place/context actions, freeze locks, native + `wasm32` & hygiene | PASS | `apps/carbide-ui/src/ribbon.rs` + `apps/carbide-ui/src/app/{mod,demos,commands,dialogs,render_voronoi,io}.rs` wire `VoronoiRibbonState`, `VoronoiZoom*`, `Voronoi bounds` window, add-seed suppression of widgets/handles/marquee, secondary-click context target capture, selection collapse & reload clamping; `wasm32-unknown-unknown` clippy `-D warnings` & build clean; 6/6 CI jobs `success` on run [#48596200552](https://github.com/crussella0129/carbide/actions/runs/48596200552); [e2e-tests.md](e2e-tests.md) |

## Hygiene & Compatibility Checks
- `apps/carbide-ui/src/app/*.rs`: max **819 lines** (`commands.rs` = 819, `tests.rs` = 819, `voronoi_helpers.rs` = 687, `render_voronoi.rs` = 592; all 15 files `<= 1,000`), zero `#![allow(...)]`/`#[allow(...)]` attributes.
- Target-filtered MSRV: `Cargo.toml` = `"1.89"`, `apps/carbide-ui/Cargo.toml` = `"1.95"`.
- `.crbd` `FORMAT_VERSION` unchanged at `2`; existing `state_io` and `carbide-store` v2 tests pass unchanged.
- Book & substrate checks: `check-book.sh` → `check-book: valid v2 Book (7 intent chapters)`; `check-substrate.sh` → `substrate-complete`.

## Detailed Reports
- [Unit tests](unit-tests.md)
- [Integration tests](integration-tests.md)
- [End-to-end tests](e2e-tests.md)
