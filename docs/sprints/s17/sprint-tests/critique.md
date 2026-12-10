# Sprint 17 Test Critique

- **Reviewer:** Independent read-only Test Critic (`research` subagent `c420c6bf-cd2b-4b25-b4fb-fc6a29d8dd5d`)

## Concerns
1. `C-001` [minor] — Integration test count typo in `docs/sprints/s17/sprint-tests/integration-tests.md:8` listed `carbide-formula` default integration tests as `69/69` instead of `59/59` (`3 + 3 + 9 + 35 + 4 + 1 + 4 = 59`; total `348 passed, 0 failed` is exact). **Resolved:** Fixed `69/69` → `59/59` in `integration-tests.md`.
2. `C-002` [caveat] — No automated `CarbideApp` frame/interaction tests (`T-003`/`T-004`): engine mutations (`carbide-formula`) and pure UI helpers (`voronoi_helpers.rs`, 6 new tests) are tested via `cargo test`, while `CarbideApp` methods, `rebind_sheet_ids` clamping, `draw_voronoi_grid` zoom/suppression/context menu, and `voronoi_bounds_window` are verified by code inspection and native + `wasm32` `clippy -D warnings` (disclosed in `unit-tests.md`).
3. `C-003` [minor] — `"Add seed here"` remains enabled in the Voronoi context menu when right-clicking inside the Voronoi panel but outside `voronoi_lattice.bounds` (`apps/carbide-ui/src/app/render_voronoi.rs:215-226`); selecting it fails safely and surfaces the validation error in the non-fatal error banner.

## Confidence: proceed-with-caveats
Independent audit of commit `cb60390` (incorporating `767baec`, `04b342d`, `9aa9997`, `0d4b30e`) confirms all local verification gates pass (`cargo fmt --check` root + UI, `cargo test --workspace` 348/348, `cargo test -p carbide-formula --features native` 243/243 with 11/11 `persistence.rs`, `cargo test -p carbide-formula --features python` 251/251, `cargo test --manifest-path apps/carbide-ui/Cargo.toml` 324/324, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy` native + `wasm32-unknown-unknown -- -D warnings`, and `wasm32` build), **6/6** GitHub Actions CI jobs succeeded on run `#48596200552`, `.crbd` `FORMAT_VERSION` remains `2`, `apps/carbide-ui/src/app/*.rs` are all `<= 819` lines (0 `#[allow(...)]` attributes), MSRV remains `1.89` (root) / `1.95` (UI), and all 5 Plan Critic concerns (`C-001`–`C-005`) were honored.
