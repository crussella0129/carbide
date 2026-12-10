Finalized - DO NOT EDIT

# Sprint 17 Test Plan

## Intent Traceability
| Intent | Acceptance criterion | Build task / EARS clause | Verification |
|--------|----------------------|--------------------------|--------------|
| [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md) | AC-1: `WorkbookEngine` supports `add_voronoi_seed`, `remove_voronoi_seed`, and `set_voronoi_bounds` with formula remapping, native/volatile/sibling isolation, and `.crbd` v2 persistence | T-001 / WHEN seeds are added, deleted, or bounds resized THEN valid mutations recompute neighbors, compact `V(n)`/`V(a):V(b)` refs, turn deleted refs to `REF_DELETED` (`#REF!`), reject invalid inputs atomically, clear `self.native` for `sheet`, keep sibling sheets untouched, and round-trip `.crbd` v2 | `verify_engine_voronoi_editing` |
| [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md) | AC-2: Zoom-aware `VoronoiViewport`, safe drag clamping, scaled widget pop-out, bounds draft, and UI delete remapping helpers | T-002 / WHEN `VoronoiViewport`, `apply_seed_drag_scaled`, `pop_out_widget_center_scaled`, `cells_in_screen_rect_vp`, `remap_voronoi_ui_on_delete`, and `VoronoiBoundsDraft` run across asymmetric bounds, narrow spans, zoom factors, and deletes THEN geometry transforms round-trip accurately and UI maps compact cleanly without panicking | `verify_ui_voronoi_helpers` |
| [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md) | AC-3: `apps/carbide-ui` contextual Voronoi ribbon, zoom, bounds dialog, click-to-place/context menu, freeze guards, and native + `wasm32` build/hygiene | T-003, T-004 / WHEN ribbon/menu/render paths compile and test across native + `wasm32-unknown-unknown` + line/allow/MSRV/CI checks THEN all checks and 6/6 CI jobs pass with 0 warnings | `verify_ui_wasm32_hygiene_and_ci` |

## Execution Order Guarantee
All verification gates below run in full after `T-004` completes (in addition to incremental per-task checks after `T-001`–`T-004`).

## Unit Tests
### UI Voronoi helpers & UI suite (`apps/carbide-ui`, T-002, T-003, T-004)
- **Intent:** [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md)
- `verify_ui_voronoi_helpers`: `cargo test --manifest-path apps/carbide-ui/Cargo.toml` covering:
  - `VoronoiViewport` projection round-trips (`lattice_to_screen` / `screen_to_lattice` / `screen_delta_to_lattice` / `bounds_screen_rect`, plus zero-area panel `scale` floor guard `C-005`) across custom asymmetric bounds and zoom `0.5x` / `2.0x`.
  - `apply_seed_drag` narrow-bounds non-panic clamp (`[0.0, 0.0, 4.0, 4.0]`) and `apply_seed_drag_scaled` screen-delta division across zoom scales.
  - `pop_out_widget_center_scaled` maintains constant visual clearance in screen space across zoom scales.
  - `cells_in_screen_rect_vp` selects expected Voronoi cells under custom bounds and zoom.
  - `remap_voronoi_ui_on_delete` compacts `FormatMap<VoronoiCoord>`, `Widgets<VoronoiCoord>`, and `NoteMap<VoronoiCoord>` across seed deletion (`< removed` kept, `== removed` dropped, `> removed` decremented), plus selection/history collapse & `.crbd` open cursor clamping (`C-002`).
  - `VoronoiBoundsDraft::parse` accepts valid floats and rejects malformed, non-finite, or `min >= max` bounds.
  - Existing `ribbon` (`fit_count_tightens_overflow_at_common_window_widths`) and `app::io` tests pass unchanged.

### Engine Voronoi unit tests (`carbide-formula`, T-001)
- **Intent:** [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md)
- `verify_engine_voronoi_editing` (unit subset in `crates/carbide-formula/src/engine.rs`):
  - `add_voronoi_seed`: appends seed, assigns `V(n)`, recomputes `NEIGHBORS(...)`, rejects out-of-bounds / non-finite / coincident (`< 1e-6`) atomically.
  - `remove_voronoi_seed`: compacts cells above deleted index, rewrites `V(n)` and `V(a):V(b)` ranges, replaces references to deleted seed (`V(k)`, `V(k):V(k)`) with `REF_DELETED` -> `#REF!` (remaining `#REF!` even after a later `add_voronoi_seed`), preserves `"V(2)"` string literals and `MYV(2)` idents, and rejects OOR index or last-seed deletion (`len <= 1`).
  - `set_voronoi_bounds`: preserves in-bounds seeds, clamps out-of-bounds seeds inside new bounds safely (including small bounds), rejects degenerate/non-finite/coincident-collapse atomically, and preserves `frozen`.

## Integration Tests
### Engine `.crbd` round-trip, sibling isolation & `--features native` / `--features python` (`carbide-formula`, T-001)
- **Intent:** [INT-0007](../../../intents/INT-0007-voronoi-editing-completeness.md)
- `verify_engine_voronoi_editing` (`cargo test --workspace`, `--features native`, `--features python`):
  - `crates/carbide-formula/tests/persistence.rs`: custom Voronoi seed add, delete (with compacted cells & `#REF!`), and edited bounds survive `.crbd` v2 `save_bytes` -> `open_bytes` cleanly while sibling Hex `=RANDBETWEEN(1,1000000)` stays untouched.
  - `#[cfg(feature = "native")]` integration test confirming `remove_voronoi_seed` / `add_voronoi_seed` / `set_voronoi_bounds` invalidate stale compiled `self.native` programs.

## End-to-End Tests
- **Status:** possible
- `verify_ui_wasm32_hygiene_and_ci`:
  - `cargo fmt --all -- --check` and `cargo fmt --manifest-path apps/carbide-ui/Cargo.toml -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`, `--features native`, `--features python`
  - `cargo clippy --manifest-path apps/carbide-ui/Cargo.toml --all-targets -- -D warnings`
  - `cargo clippy --manifest-path apps/carbide-ui/Cargo.toml --target wasm32-unknown-unknown --all-targets -- -D warnings`
  - `cargo build --manifest-path apps/carbide-ui/Cargo.toml --target wasm32-unknown-unknown`
  - Line-count check (`apps/carbide-ui/src/app/*.rs` all `<= 1,000`), zero `#!?[allow(` check (`0` matches), target-filtered MSRV (`root == 1.89`, `ui == 1.95`), **6/6 GitHub Actions CI jobs `success`**, plus `check-substrate.sh` and `check-book.sh`.
