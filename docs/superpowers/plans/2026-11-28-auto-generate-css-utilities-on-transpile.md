# Auto-generate CSS utilities during `transpile_dir` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let an app generate its class-utilities sheet automatically from the `transpile_dir` call it already makes, with no extra build-dependency and no extra `write_generated` call.

**Architecture:** Add an opt-in, native-only `utilities` feature to the `supersolid` crate. When on, the public `supersolid::build::transpile_dir` runs the existing transpile pass (unchanged) and then calls `superui_css_utilities::write_generated`, surfacing dropped classes as `cargo:warning`. Off by default, so the common case and `superui`'s wasm/runtime dependency on `supersolid` are untouched.

**Tech Stack:** Rust, Cargo features + resolver v2, `superui_css_utilities` (encre-css + headless-Bevy flair oracle), `superui_paths` path conventions.

**Spec:** `docs/superpowers/specs/2026-11-28-auto-generate-css-utilities-on-transpile-design.md`

## Global Constraints

- The optional `superui_css_utilities` dependency is declared **only under `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`** and is `optional = true, default-features = false`. `supersolid`'s wasm graph must stay free of `bevy`/`encre-css`.
- `supersolid`'s `default` feature set stays **empty** — `utilities` is never on by default.
- `utilities = ["superui_css_utilities/oracle"]` (the `oracle` feature is required for `write_generated`; the `crate/feature` form also enables the optional dependency).
- `superui_css_utilities::write_generated(ui_dir: &str) -> Vec<Diagnostic>` stays public and unchanged; the runtime `superui::utilities::regenerate_utilities` caller is untouched.
- Dropped-class warning line, copied verbatim: `cargo:warning=superui/utilities: dropped `{}` — {}` with `(d.class, d.reason)`.
- Dependency version string matches the current workspace crate version (the repo's intra-crate path deps use `version = "0.4.1"`; use whatever the sibling crates currently declare).
- `transpile_dir_impl` and its existing unit tests in `crates/supersolid/src/build.rs` must not change behavior.

## Review Focus

- **HMR build (`CARGO_FEATURE_HMR` set):** the utilities sheet must NOT be written (the live runtime path owns it). → Task 1 skip test.
- **No utility classes in the dir:** the sheet must still be written (header-only) so the stylesheet's `@import` never dangles. → Task 1 "writes header-only sheet" assertion.
- **Feature off (default):** `supersolid`'s dependency graph must not contain `superui_css_utilities`/`bevy`. → Task 1 `cargo tree` verification.
- **Feature on, as build-dependency:** the dependency resolves (build scripts compile for the host, so the native-only dep is present). → Task 1 `cargo tree --features utilities` verification.
- **Example build with the feature:** `todomvc_supersolid` still builds and its generated sheet appears. → Task 2 build + file check.

---

### Task 1: `utilities` feature auto-generates the sheet in `transpile_dir`

**Files:**
- Modify: `crates/supersolid/Cargo.toml` (add `[features]` + the native-only optional dependency)
- Modify: `crates/supersolid/src/build.rs` (wrap `transpile_dir`; add `generate_utilities_impl`; add two feature-gated unit tests in the existing `mod tests`)

**Interfaces:**
- Consumes: `superui_css_utilities::write_generated(ui_dir: &str) -> Vec<superui_css_utilities::Diagnostic>` (fields `class: String`, `reason: String`); the existing private `transpile_dir_impl(ui_dir: &str, skip: bool)` and the test helper `temp_ui_dir(tag: &str) -> PathBuf`; `superui_paths::GENERATED_DIR` (`.superui/build`).
- Produces: unchanged public `supersolid::build::transpile_dir(ui_dir: &str)`; private `generate_utilities_impl(ui_dir: &str, skip: bool)` (only compiled under `feature = "utilities"`).

- [ ] **Step 1: Write the failing tests** — append to the `mod tests` block in `crates/supersolid/src/build.rs`:

```rust
#[cfg(feature = "utilities")]
#[test]
fn generate_utilities_writes_sheet() {
    use super::generate_utilities_impl;
    let dir = temp_ui_dir("util_writes");
    std::fs::write(dir.join("app.tsx"), "const a = <div class=\"flex\"/>;").unwrap();
    let dir_str = dir.to_string_lossy().replace('\\', "/");

    generate_utilities_impl(&dir_str, false);

    let sheet = dir.join(".superui").join("build").join("utilities.generated.css");
    assert!(sheet.exists(), "expected generated utilities sheet {sheet:?}");
    let css = std::fs::read_to_string(&sheet).unwrap();
    assert!(css.contains("superui class utilities"), "sheet must carry the generated header:\n{css}");
}

#[cfg(feature = "utilities")]
#[test]
fn generate_utilities_writes_header_only_sheet_when_no_classes() {
    use super::generate_utilities_impl;
    let dir = temp_ui_dir("util_empty");
    std::fs::write(dir.join("app.tsx"), "const a = 1;").unwrap();
    let dir_str = dir.to_string_lossy().replace('\\', "/");

    generate_utilities_impl(&dir_str, false);

    let sheet = dir.join(".superui").join("build").join("utilities.generated.css");
    assert!(sheet.exists(), "header-only sheet must still be written so @import never dangles");
}

#[cfg(feature = "utilities")]
#[test]
fn generate_utilities_skips_under_hmr() {
    use super::generate_utilities_impl;
    let dir = temp_ui_dir("util_hmr");
    std::fs::write(dir.join("app.tsx"), "const a = <div class=\"flex\"/>;").unwrap();
    let dir_str = dir.to_string_lossy().replace('\\', "/");

    generate_utilities_impl(&dir_str, true);

    let sheet = dir.join(".superui").join("build").join("utilities.generated.css");
    assert!(!sheet.exists(), "skip=true (HMR) must not write the sheet, found {sheet:?}");
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p supersolid --features utilities build::tests::generate_utilities`
Expected: FAIL to compile — `generate_utilities_impl` is undefined and/or the `utilities` feature / optional dependency do not exist yet.

- [ ] **Step 3: Add the Cargo wiring** in `crates/supersolid/Cargo.toml`:

```toml
[features]
# Build-time: also generate <ui_dir>/.superui/build/utilities.generated.css from
# class-utility names during transpile_dir. Native-only, off by default.
utilities = ["superui_css_utilities/oracle"]

[target.'cfg(not(target_arch = "wasm32"))'.dependencies]
superui_css_utilities = { path = "../superui_css_utilities", version = "0.4.1", optional = true, default-features = false }
```

(Match the `version` to the sibling crates' current value if it is not `0.4.1`.)

- [ ] **Step 4: Implement the wrapper and post-step** in `crates/supersolid/src/build.rs`. Rewrite the public `transpile_dir` so it computes the skip flag once, runs the unchanged `transpile_dir_impl`, then runs utilities generation only when the feature is on; add the private helper. `transpile_dir_impl` itself is unchanged.

```rust
pub fn transpile_dir(ui_dir: &str) {
    let skip = std::env::var_os("CARGO_FEATURE_HMR").is_some();
    transpile_dir_impl(ui_dir, skip);
    #[cfg(feature = "utilities")]
    generate_utilities_impl(ui_dir, skip);
}

#[cfg(feature = "utilities")]
fn generate_utilities_impl(ui_dir: &str, skip: bool) {
    if skip {
        return;
    }
    for d in superui_css_utilities::write_generated(ui_dir) {
        println!(
            "cargo:warning=superui/utilities: dropped `{}` — {}",
            d.class, d.reason
        );
    }
}
```

Update the `transpile_dir` doc comment to note it also generates the utilities sheet when built with the `utilities` feature.

- [ ] **Step 5: Run the feature-on tests to verify they pass**

Run: `cargo test -p supersolid --features utilities build::tests::generate_utilities`
Expected: PASS (3 tests). Note: this compiles the headless-Bevy oracle, so the first build is slow.

- [ ] **Step 6: Verify no regression and no feature leak (default build)**

Run: `cargo test -p supersolid` then `cargo tree -p supersolid -e normal`
Expected: existing `transpile_dir_impl` tests PASS; the `cargo tree` output does NOT list `superui_css_utilities` or `bevy`.

- [ ] **Step 7: Verify the feature-on graph resolves the dependency**

Run: `cargo tree -p supersolid --features utilities -e normal`
Expected: output lists `superui_css_utilities` (and transitively `bevy`).

- [ ] **Step 8: Commit**

```bash
git add crates/supersolid/Cargo.toml crates/supersolid/src/build.rs
git commit -m "feat(supersolid): generate utilities sheet in transpile_dir behind utilities feature"
```

---

### Task 2: Migrate `todomvc_supersolid` to the feature

**Files:**
- Modify: `examples/todomvc_supersolid/Cargo.toml` (build-dependencies)
- Modify: `examples/todomvc_supersolid/build.rs`

**Interfaces:**
- Consumes: the `supersolid` `utilities` feature from Task 1.

- [ ] **Step 1: Update `[build-dependencies]`** in `examples/todomvc_supersolid/Cargo.toml` — remove the `superui_css_utilities` entry and enable the feature on the existing `supersolid` entry:

```toml
[build-dependencies]
# Host-only: pre-transpile app.tsx -> app.generated.js and generate the
# class-utilities sheet for wasm / no-HMR native (via the `utilities` feature).
supersolid = { path = "../../crates/supersolid", features = ["utilities"] }
```

- [ ] **Step 2: Reduce `build.rs`** to the single transpile call (the HMR skip, `rerun-if-changed`, and `write_generated` loop now live inside `transpile_dir`):

```rust
//! Pre-transpile this example's `.tsx` to `.superui/build/*.js` and generate the
//! class-utilities sheet for wasm / no-HMR native builds. Runs on the HOST; both
//! steps skip under `--features hmr` (that build uses the live asset-time path).
fn main() {
    supersolid::build::transpile_dir("assets/ui/todomvc_supersolid");
}
```

- [ ] **Step 3: Build the example and verify the sheet is generated**

Run: `cargo build -p todomvc_supersolid`
Expected: builds successfully; `examples/todomvc_supersolid/assets/ui/todomvc_supersolid/.superui/build/utilities.generated.css` exists and begins with the `/* superui class utilities` header.

- [ ] **Step 4: Commit**

```bash
git add examples/todomvc_supersolid/Cargo.toml examples/todomvc_supersolid/build.rs
git commit -m "refactor(todomvc): drop superui_css_utilities build-dep; use supersolid utilities feature"
```

---

### Task 3: Update docs, the supersolid plugin skill, and release hygiene

**Files:**
- Modify: `website/src/docs/concepts/styling.md`
- Modify: `plugins/bevy_superui/skills/supersolid/references/class-utilities.md`
- Modify: `xtask/tests/publish_order.rs` (document the new dep edge)
- Modify: `plugins/bevy_superui/.claude-plugin/plugin.json` (plugin version bump)

**Interfaces:**
- Consumes: the new one-line `build.rs` + `features = ["utilities"]` convention from Tasks 1–2, and the `supersolid → superui_css_utilities` dependency edge Task 1 introduced.

**Note (controller rulings, carried in):** `xtask/src/lib.rs::publish_order()` needs NO change — `superui_css_utilities` already precedes `supersolid`. Do NOT bump the workspace crate version and do NOT run any `cargo publish`/release command (out of scope; the factory/PR handles crate releases).

- [ ] **Step 1: Find every doc mention of the old two-call pattern**

Run: `git grep -n "write_generated\|superui_css_utilities" -- website plugins`
Expected: a small list; use it to catch any build.rs instructions beyond the two files above (the generated reference table `website/src/docs/reference/class-utilities.md` is produced from `CATALOG` and is NOT edited by hand — leave it).

- [ ] **Step 2: Update the build.rs guidance** in `website/src/docs/concepts/styling.md` and `plugins/bevy_superui/skills/supersolid/references/class-utilities.md` to the single-call form:

```rust
// build.rs
fn main() {
    supersolid::build::transpile_dir("assets/ui");
}
```

with the build-dependency shown as `supersolid = { ..., features = ["utilities"] }`, and remove instructions to add `superui_css_utilities` as a build-dependency or to call `write_generated`. Keep the authored-stylesheet `@import ".superui/build/utilities.generated.css"` guidance as-is.

- [ ] **Step 3: Document the new publish-order dep edge** in `xtask/tests/publish_order.rs`. Task 1 added `supersolid → superui_css_utilities`, so add an assertion next to the existing `superui_css_utilities` ones that documents it:

```rust
// supersolid optionally depends on superui_css_utilities (utilities feature)
assert!(pos("superui_css_utilities") < pos("supersolid"));
```

Leave `publish_order()` and the `order.len()`/`sorted.len()` counts (17) unchanged — no crate was added. Run `cargo test -p xtask` and confirm it passes.

- [ ] **Step 4: Bump the plugin version** (releasing-crates skill: editing anything under `plugins/bevy_superui/skills/` requires it). In `plugins/bevy_superui/.claude-plugin/plugin.json`, change `"version": "0.1.4"` to `"version": "0.1.5"`. Do NOT touch the workspace crate version and do NOT run any publish command.

- [ ] **Step 5: Verify the docs read correctly**

Run: `git grep -n "write_generated" -- website plugins`
Expected: no remaining instruction telling an app author to call `write_generated` or add `superui_css_utilities` to `[build-dependencies]` (a mention in the design/spec history is fine).

- [ ] **Step 6: Commit**

```bash
git add website/src/docs/concepts/styling.md plugins/bevy_superui/skills/supersolid/references/class-utilities.md xtask/tests/publish_order.rs plugins/bevy_superui/.claude-plugin/plugin.json
git commit -m "docs(utilities): show one-line build.rs via supersolid utilities feature"
```
