# Sprint 17 End-to-End Tests

## Scope
- `verify_ui_wasm32_hygiene_and_ci`: `wasm32-unknown-unknown` clippy `-D warnings` & build, target-filtered MSRV alignment (`root = 1.89`, `ui = 1.95`), GitHub Actions CI run across all 6 jobs on `dev`, plus Book v2 and Sprint Loops substrate validation.

## Execution & Results
1. **WebAssembly (`wasm32-unknown-unknown`) & Formatting Verification (`cb60390adda499a7922e51059c1ae33701b2dfd3`):**
   - `cargo fmt --all -- --check` — **PASS** (exit 0)
   - `cargo clippy --workspace --all-targets -- -D warnings` — **PASS** (exit 0, 0 warnings)
   - `cargo clippy --manifest-path apps/carbide-ui/Cargo.toml --target wasm32-unknown-unknown --all-targets -- -D warnings` — **PASS** (exit 0, 0 warnings)
   - `cargo build --manifest-path apps/carbide-ui/Cargo.toml --target wasm32-unknown-unknown` — **PASS** (exit 0)
2. **Target-filtered MSRV verification (`cargo metadata --filter-platform`):**
   - Root workspace (`Cargo.toml`, `x86_64-unknown-linux-gnu` + `x86_64-pc-windows-msvc`, `--all-features`): max MSRV = **`1.89`** (`Cargo.toml` `[workspace.package].rust-version = "1.89"`).
   - UI workspace (`apps/carbide-ui/Cargo.toml`, `x86_64-unknown-linux-gnu` + `x86_64-pc-windows-msvc` + `wasm32-unknown-unknown`): max MSRV = **`1.95`** (`apps/carbide-ui/Cargo.toml` `[package].rust-version = "1.95"`).
3. **GitHub Actions CI on `dev` (`cb60390adda499a7922e51059c1ae33701b2dfd3`):**
   - Run [#48596200552](https://github.com/crussella0129/carbide/actions/runs/48596200552) — overall conclusion: **`success`** (**6/6 jobs green**):
     - `rustfmt + clippy`: `success`
     - `build + test (ubuntu-latest)`: `success`
     - `build + test (windows-latest)`: `success`
     - `native compile pipeline`: `success`
     - `python engine`: `success`
     - `web front-end (wasm + native)`: `success`
4. **Book v2 & Sprint Loops Substrate Validation:**
   - `bash .../check-book.sh` → `check-book: valid v2 Book (7 intent chapters)` (exit 0)
   - `bash .../check-substrate.sh` → `substrate-complete` (exit 0)
