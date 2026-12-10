# Sprint 17 Research Report — Voronoi Editing Completeness

## Intents Reviewed
- [INT-0005 — Post-rename product feature roadmap](../../../intents/INT-0005-post-rename-product-roadmap.md) (umbrella roadmap; item 2 split into `INT-0007`)
- [INT-0007 — Voronoi editing completeness](../../../intents/INT-0007-voronoi-editing-completeness.md) (state: `planned`)

## Summary
Researched item 2 of `INT-0005` (Voronoi editing completeness per ADR-012, ADR-013 `C-006`, and ADR-014): adding/removing Voronoi seeds, editing bounds, and removing the 1:1 no-zoom assumption across `crates/carbide-formula/src/engine.rs` and `apps/carbide-ui/src/app/`. Confirmed that `.crbd` `FORMAT_VERSION = 2` already persists arbitrary `Vec<[f32; 2]>` seeds and `[f32; 4]` bounds in `VoronoiConfig` with zero schema changes needed. Identified four concrete correctness pitfalls to resolve in the implementation: permanent ref invalidation on seed deletion, sibling-sheet volatile isolation during Voronoi config updates, narrow-bounds `f32::clamp` panics, and line-count/borrow hygiene in `apps/carbide-ui`.

## Findings

### 1. Existing Voronoi Foundation (`carbide-tess`, `carbide-formula`)
- `crates/carbide-tess/src/voronoi.rs` already validates `VoronoiLattice::new(seeds, bounds)` against empty seed lists, coincident seeds (`length_squared() < 1e-6`), and non-finite or inverted bounds (`min >= max`).
- `VoronoiConfig` (`seeds: Vec<[f32; 2]>`, `bounds: [f32; 4]`, `frozen: bool`) persists cleanly in `workbook.json` (`FORMAT_VERSION = 2`), so seed count changes, seed removal, and bounds edits serialize with zero format changes.
- In `WorkbookEngine::set_voronoi_seeds` (`crates/carbide-formula/src/engine.rs:928-1023`), two gaps were found for Sprint 17 mutations:
  1. `#[cfg(feature = "native")] self.native.clear()` cleared native programs across *all* sheets rather than scoping to `k.sheet != sheet`, and the trailing volatile loop (`for c in self.volatile.clone()`) could re-evaluate sibling-sheet volatile formulas such as Hex's `=RANDBETWEEN(1,6)` during a Voronoi seed move or edit.
  2. There are no `add_voronoi_seed`, `remove_voronoi_seed`, or `set_voronoi_bounds` methods on `WorkbookEngine`.

### 2. Seed Deletion & `V(n)` Formula Reference Remapping
- Because Voronoi addresses use dense zero-based indices (`V(0)..V(N-1)`), deleting seed `k` shifts seeds `(k+1)..N` down by 1.
- If a formula holds `=V(k)` (direct ref) or `=SUM(V(k):V(k))` (degenerate self-range), simply leaving `V(k)` in place would either fail silently or re-bind to whatever new seed later occupies index `k` when `add_voronoi_seed` runs.
- Verified in `crates/carbide-formula/src/excellite/eval.rs:65-67` that an unbound `Expr::Var(name)` evaluates via `EvalError::Ref` → `CellError::Ref` (`#REF!`). Therefore, replacing references to a deleted seed `V(k)` with `REF_DELETED` produces an immediate, persistent `#REF!` error that never silently re-attaches when another seed is added later, while keeping case-insensitive `V(n)` and `V(a):V(b)` ranges for `i > k` cleanly decremented (`i - 1`), and skipping double-quoted strings `"..."` and identifier prefixes such as `MYV(2)`.

### 3. Zoom Scaling & Narrow-Bounds Clamping Safety (`apps/carbide-ui`)
- Currently `draw_voronoi_grid` (`apps/carbide-ui/src/app/render_voronoi.rs:31`) sets `origin = response.rect.center()` directly at 1:1 lattice-to-pixel scale, meaning custom enlarged bounds overflow the panel, tiny bounds look minuscule, and `apply_seed_drag` / `WIDGET_POP_OUT_OFFSET` (`voronoi_helpers.rs:30, 121`) assume 1 lattice unit == 1 screen pixel (`ADR-013 C-006`).
- Introducing `VoronoiViewport::from_panel(panel_rect, bounds, user_zoom)` computes `fit_scale` from the panel dimensions vs. `bounds` and multiplies by clamped `user_zoom` (`0.25..=4.0`), centering `bounds` cleanly at `panel_rect.center()` regardless of asymmetric `[min_x, min_y, max_x, max_y]`.
- In `voronoi_helpers.rs:40-45`, `apply_seed_drag` uses a hardcoded `VORONOI_DRAG_INSET = 2.0`. If a user sets narrow bounds (e.g., width `< 4.0`), `min_x = bounds[0] + 2.0 > max_x = bounds[2] - 2.0`, causing `f32::clamp` to panic! Scaling `inset = VORONOI_DRAG_INSET.min(((bounds_span) * 0.25).max(0.0))` in both `apply_seed_drag` and `WorkbookEngine::set_voronoi_bounds` makes clamping panic-free for arbitrary valid bounds while preserving exact `2.0` inset for bounds `>= 8.0`.

### 4. Module Line Budget & File Sizes
- Measured `apps/carbide-ui/src/app/*.rs` headroom: `voronoi_helpers.rs` (348 lines), `commands.rs` (662 lines), `dialogs.rs` (485 lines), `render_voronoi.rs` (556 lines), `mod.rs` (701 lines), `demos.rs` (340 lines), `io.rs` (703 lines). All have ample headroom to remain well under the `1,000`-line limit (`max = 819` in `tests.rs`, untouched).
- Updating `GROUP_WIDTHS[10]` in `apps/carbide-ui/src/ribbon.rs` from `138.0` to `350.0` (only active when on `ActiveSheet::Voronoi`) keeps `fit_count(GROUP_WIDTHS, 1280/1366/1440)` unchanged (`5/6/6 >= 5/5/6`).

## Sources
1. `crates/carbide-tess/src/voronoi.rs` — `VoronoiLattice`, `VoronoiConfig`, `parse_voronoi`, coincidence/bounds validation.
2. `crates/carbide-formula/src/engine.rs` — `set_voronoi_seeds`, `voronoi_lattice`, `voronoi_frozen`, `set_voronoi_frozen`, `rebuild_dag`.
3. `crates/carbide-formula/src/excellite/eval.rs` — `Expr::Var` `#REF!` handling.
4. `apps/carbide-ui/src/app/{voronoi_helpers,render_voronoi,commands,dialogs,mod,demos,io}.rs` and `apps/carbide-ui/src/ribbon.rs`.
5. `docs/history/decisions-legacy.md` (ADR-012, ADR-013, ADR-014).
