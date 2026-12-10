# INT-0007 — Voronoi editing completeness

<!-- sprint-loop-intent-v2 -->
- **Intent ID:** INT-0007
- **State:** realized
- **Work evidence:** [Sprint 17 build-plan.md](../sprints/s17/sprint-plans/build-plan.md) (`T-001`–`T-004`)
- **Completion evidence:** [T-001 (sprint 17)](../work/completed-tasks.md#t-001-sprint-17), [T-002 (sprint 17)](../work/completed-tasks.md#t-002-sprint-17), [T-003 (sprint 17)](../work/completed-tasks.md#t-003-sprint-17), [T-004 (sprint 17)](../work/completed-tasks.md#t-004-sprint-17)
- **Code evidence:** [crates/carbide-formula/src/engine.rs](../../crates/carbide-formula/src/engine.rs) (`767baec`), [apps/carbide-ui/src/app/voronoi_helpers.rs](../../apps/carbide-ui/src/app/voronoi_helpers.rs) (`04b342d`, `0d4b30e`), [apps/carbide-ui/src/ribbon.rs](../../apps/carbide-ui/src/ribbon.rs) (`9aa9997`), [apps/carbide-ui/src/app/mod.rs](../../apps/carbide-ui/src/app/mod.rs) (`9aa9997`), [apps/carbide-ui/src/app/demos.rs](../../apps/carbide-ui/src/app/demos.rs) (`9aa9997`), [apps/carbide-ui/src/app/commands.rs](../../apps/carbide-ui/src/app/commands.rs) (`9aa9997`), [apps/carbide-ui/src/app/dialogs.rs](../../apps/carbide-ui/src/app/dialogs.rs) (`9aa9997`, `0d4b30e`), [apps/carbide-ui/src/app/render_voronoi.rs](../../apps/carbide-ui/src/app/render_voronoi.rs) (`0d4b30e`), [apps/carbide-ui/src/app/io.rs](../../apps/carbide-ui/src/app/io.rs) (`0d4b30e`)
- **Test evidence:** [Sprint 17 test-report.md](../sprints/s17/sprint-tests/test-report.md), [Sprint 17 critique.md](../sprints/s17/sprint-tests/critique.md), [crates/carbide-formula/tests/persistence.rs](../../crates/carbide-formula/tests/persistence.rs) (`767baec`), [GitHub Actions CI run #48596200552](https://github.com/crussella0129/carbide/actions/runs/48596200552) (6/6 jobs `success` on `cb60390`)
- **Documentation evidence:** [Sprint 17 research-report.md](../sprints/s17/sprint-research/research-report.md), [Sprint 17 build-plan.md](../sprints/s17/sprint-plans/build-plan.md), [Sprint 17 test-plan.md](../sprints/s17/sprint-plans/test-plan.md)

## Intent
Deliver the second post-rename product capability deferred in ADR-012 / ADR-014 and tracked in [INT-0005](INT-0005-post-rename-product-roadmap.md): complete interactive Voronoi tessellation editing across `carbide-formula` (`WorkbookEngine`) and `apps/carbide-ui` — adding and deleting seeds (with index compaction and formula reference remapping), editing custom bounding rectangles, and zoom-aware coordinate/drag/widget pop-out rendering without breaking `.crbd` `FORMAT_VERSION` (`2`).

## Acceptance criteria
1. **Engine Voronoi seed & bounds mutations (`AC-1`):** `WorkbookEngine` provides `add_voronoi_seed` (explicitly checking finite coordinates inside `cfg.bounds` as well as `to_lattice()`), `remove_voronoi_seed` (with `Sheet.cells` compaction for `i > index`, `V(n)` and `V(a):V(b)` formula reference remapping skipping strings/prefixed-or-dotted idents, `REF_DELETED` invalidation for deleted seeds, and rejection of deleting the last remaining seed), and `set_voronoi_bounds` (validating finite non-degenerate bounds, safely clamping out-of-bounds seeds inside the updated rectangle, and rejecting coincident collapse), all using atomic validation-before-mutation, stale `self.native` cleanup for `sheet`, DAG/volatile rebuild, sheet-scoped evaluation returning changed `Vec<CellRef>` (leaving sibling sheets untouched), and `.crbd` v2 round-trip persistence.
2. **Zoom-aware geometry & UI state helpers (`AC-2`):** Pure helpers in `apps/carbide-ui/src/app/voronoi_helpers.rs` implement `VoronoiViewport` (`from_panel` with positive `scale` floor, `lattice_to_screen`, `screen_to_lattice`, `screen_delta_to_lattice`, `bounds_screen_rect`), `apply_seed_drag_scaled` (with safe narrow-bounds inset clamping so `f32::clamp` never panics), `pop_out_widget_center_scaled`, `cells_in_screen_rect_vp`, `remap_voronoi_ui_on_delete` (synchronizing `FormatMap`, `Widgets`, and `NoteMap` on seed deletion), and `VoronoiBoundsDraft` validation, all verified by headless unit tests while preserving existing callers.
3. **UI Voronoi editing & zoom parity (`AC-3`):** `apps/carbide-ui` wires contextual Voronoi ribbon controls (`+ Seed`, `Delete`, `Bounds…`, `Freeze Seeds`, `−` / `%` / `+` via dedicated `RibbonAction::VoronoiZoom*`), `Ctrl + scroll` panel zoom, Voronoi right-click context menu actions captured on the exact secondary-click target (`Add seed here`, `Delete seed V(k)`, `Edit bounds…`), bounding-frame rendering, `VoronoiViewport` projection across every Voronoi UI pass, add-seed widget/handle/marquee suppression, floating `Voronoi bounds` editor dialog, `frozen` locks (disabling add/delete/bounds and disarming add-seed mode), full selection/history/marquee cleanup on seed deletion & `.crbd` open, and clean native + `wasm32-unknown-unknown` builds (`-D warnings`, `apps/carbide-ui/src/app/*.rs` `<= 1,000` lines/file, `0` `#[allow(...)]`).

## Rationale
ADR-012 established `Sheet.lattice_config = Some(LatticeConfig::Voronoi(VoronoiConfig { seeds, bounds, frozen }))` as the single source of truth for Voronoi geometry, and ADR-014 added proximity fade, widget pop-out, and freeze controls while explicitly deferring seed addition/deletion, bounds editing, and zoom-aware coordinate scaling (`ADR-013 C-006`). Completing these capabilities turns the Voronoi tab from a fixed 8-seed demo into a genuinely editable non-uniform tessellation sheet.

## Alternatives
- **Rebuild Voronoi coordinates with opaque UUIDs instead of dense `V(0)..V(N-1)` indices:** breaks backward compatibility with `.crbd` `FORMAT_VERSION = 2` workbooks and human-readable `V(n)` formula notation. Dense index compaction with explicit formula remapping preserves v2 compatibility and matches row/column deletion semantics.

## Consequences
- `.crbd` `FORMAT_VERSION` remains `2` (custom seeds and bounds already serialize in `VoronoiConfig`).
- Root MSRV (`1.89`) and UI MSRV (`1.95`) remain unchanged with no new crate dependencies.

## Transition history
- 2026-12-10: split from `INT-0005` item 2 (ADR-012 / ADR-014 deferred item) as `proposed` during Sprint 17 Research Phase.
- 2026-12-10: `proposed` → `planned` (Sprint 17 Plan Phase: `T-001`–`T-004` in `docs/sprints/s17/sprint-plans/build-plan.md`).
- 2026-12-10: `planned` → `active` (Sprint 17 Build Phase started).
- 2026-12-10: `active` → `realized` (Sprint 17 Test & Loop closeout; Test Critic `proceed-with-caveats` with `C-001` fixed; CI run `#48596200552` 6/6 `success` on `cb60390`).
