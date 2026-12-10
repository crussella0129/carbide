# Sprint 17 Integration Tests

## Scope
- `verify_engine_voronoi_editing` (full default workspace, `--features native`, and `--features python`, `T-001`)

## Execution & Results (verified commit `cb60390adda499a7922e51059c1ae33701b2dfd3`)
1. **Default workspace integration suites (`cargo test --workspace`):**
   - Total across workspace: **348 passed, 0 failed** (`carbide-core` 8/8, `carbide-formula` lib 178/178 + integration 59/59, `carbide-store` 16/16, `carbide-tess` 77/77 + integration 10/10 — zero ignored, zero skipped).
   - `crates/carbide-formula/tests/persistence.rs`: **9 passed, 0 failed**, including `voronoi_edits_preserve_sibling_volatile_and_roundtrip_crbd` (verifying `add_voronoi_seed`, `remove_voronoi_seed`, and `set_voronoi_bounds` keep sibling Hex `=RANDBETWEEN(1, 1000000)` untouched, propagate `#REF!`, and survive `.crbd` v2 `save_bytes`/`open_bytes` intact).
2. **Native compile pipeline (`--features native`):**
   - `cargo clippy -p carbide-formula --features native --all-targets -- -D warnings` — **PASS** (0 warnings)
   - `cargo test -p carbide-formula --features native` — **243 passed, 0 failed** (`180` unit + `63` integration, including **11/11** in `persistence.rs` with new `remove_voronoi_seed_clears_stale_native_programs` confirming stale promoted `cdylib` entries are invalidated when deleting seeds, and `native_differential` 2/2).
3. **Python engine pipeline (`--features python`):**
   - `cargo clippy -p carbide-formula --features python --all-targets -- -D warnings` — **PASS** (0 warnings)
   - `cargo test -p carbide-formula --features python` — **251 passed, 0 failed** (`189` unit + `62` integration, including `cross_engine` 3/3 and `persistence.rs` 9/9).
