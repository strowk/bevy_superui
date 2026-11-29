# Auto-generate CSS utilities during `transpile_dir`

**Date:** 2026-11-28
**Status:** Design approved (author-selected per task authorization)

## Problem

An app that uses class utilities currently needs a two-line, two-dependency
`build.rs`:

```rust
fn main() {
    supersolid::build::transpile_dir("assets/ui");
    superui_css_utilities::write_generated("assets/ui");
}
```

The second line requires adding `superui_css_utilities` to `[build-dependencies]`
and hand-wiring the HMR skip, `cargo:rerun-if-changed`, and dropped-class
diagnostics (as `examples/todomvc_supersolid/build.rs` does today). The author
should not have to add that dependency or call that method: generating the
utility sheet should fall out of the transpile pass they already run.

## Goal

Using class utilities requires **no extra build-dependency and no extra call**.
A utilities-using app's `build.rs` stays exactly:

```rust
fn main() {
    supersolid::build::transpile_dir("assets/ui");
}
```

The only change the author makes is enabling a feature on the `supersolid`
build-dependency they already declare:

```toml
[build-dependencies]
supersolid = { path = "...", features = ["utilities"] }
```

Apps that do not use utilities are unaffected and pull in nothing new.

## Approach

Add an opt-in, native-only `utilities` feature to the `supersolid` crate. When
enabled, `supersolid::build::transpile_dir` runs the existing transpile pass and
then also generates the class-utilities sheet by calling
`superui_css_utilities::write_generated`, surfacing dropped classes as
`cargo:warning` lines. When the feature is off (the default), `transpile_dir`
behaves exactly as it does today and `superui_css_utilities` is not in the graph.

### Why this design

- **Eliminates both objections literally.** The author's `transpile_dir` call is
  unchanged; the `write_generated` call and the `superui_css_utilities`
  build-dependency both disappear. Utility generation becomes automatic.
- **Opt-in and isolated.** The dependency is `optional = true` and declared only
  for non-wasm targets. Under Cargo's v2 resolver, enabling `supersolid`'s
  `utilities` feature in an example's `[build-dependencies]` does not turn it on
  for `superui`'s runtime (including wasm) dependency on `supersolid`. Build
  scripts always compile for the host, so the native-only dependency always
  resolves when used as a build-dependency.
- **Acyclic.** `superui_css_utilities`'s dependency tree (`encre-css`,
  `superui_css` → flair forks, `superui_paths`, `bevy`) never reaches
  `supersolid`, so the new `supersolid → superui_css_utilities` edge introduces
  no cargo dependency cycle.
- **Common case untouched.** The nine examples that only transpile keep calling
  `supersolid::build::transpile_dir` with the feature off and never involve
  utilities or `bevy` at build time.
- **Removes duplicated boilerplate.** The HMR skip, `rerun-if-changed`
  emission, and diagnostic formatting that `todomvc_supersolid/build.rs` wrote by
  hand move into `transpile_dir`.

### Rejected alternative

A new `superui_css_utilities::build::generate(ui_dir)` wrapper that calls both
`transpile_dir` and `write_generated`. Rejected: it only *consolidates* the two
dependencies/calls into one — the author still adds the `superui_css_utilities`
build-dependency and still calls a method on it, so it does not satisfy "neither
the dependency nor the call should be needed." It also inverts the natural
layering (the lightweight transpiler would be pulled in by the heavy CSS-oracle
crate).

## Components and data flow

Unchanged: `transpile_dir` → `transpile_dir_impl` writes `<stem>.js` and the
`<stem>.css` module sidecar into `<ui_dir>/.superui/build/`, emitting
`cargo:rerun-if-changed` for every served file. This logic and its unit tests are
**not modified** — `transpile_dir_impl` stays a pure transpiler.

New: the public `transpile_dir` wrapper gains a post-step. Structure:

```rust
pub fn transpile_dir(ui_dir: &str) {
    let skip = std::env::var_os("CARGO_FEATURE_HMR").is_some();
    transpile_dir_impl(ui_dir, skip);
    #[cfg(feature = "utilities")]
    if !skip {
        generate_utilities(ui_dir);
    }
}

#[cfg(feature = "utilities")]
fn generate_utilities(ui_dir: &str) {
    for d in superui_css_utilities::write_generated(ui_dir) {
        println!(
            "cargo:warning=superui/utilities: dropped `{}` — {}",
            d.class, d.reason
        );
    }
}
```

- `write_generated` scans the same top-level `.tsx`/`.ts` files `transpile_dir`
  already walks as entries. Those entries are already read and already covered by
  `transpile_dir_impl`'s `rerun-if-changed` emission, so the manual
  `rerun-if-changed` loop in `todomvc`'s build.rs becomes redundant and is
  removed.
- The HMR skip is honored: under `CARGO_FEATURE_HMR`, `transpile_dir_impl`
  returns early and utilities generation is skipped too, matching today's
  behavior (the runtime `superui::utilities::regenerate_utilities` system owns the
  sheet while the asset watcher is live).
- `write_generated` always writes the sheet (a comment-only header when no
  utilities are in use), so the authored stylesheet's
  `@import ".superui/build/utilities.generated.css"` never dangles.

## Cargo wiring (`crates/supersolid/Cargo.toml`)

```toml
[features]
# Build-time: also generate <ui_dir>/.superui/build/utilities.generated.css
# from class-utility names during transpile_dir. Native-only, off by default.
utilities = ["superui_css_utilities/oracle"]

[target.'cfg(not(target_arch = "wasm32"))'.dependencies]
superui_css_utilities = { path = "../superui_css_utilities", version = "0.4.1", optional = true, default-features = false }
```

- `utilities = ["superui_css_utilities/oracle"]` implicitly enables the optional
  dependency and turns on its `oracle` feature (required for `write_generated`).
- The dependency is declared under the non-wasm target table so `supersolid`'s
  wasm graph stays provably free of `bevy`/`encre-css` even if someone enabled
  the feature on a wasm build (which would then be a clear cargo error — utilities
  generation is host-only by nature).
- `default` is left empty (no `utilities`); `superui`'s existing runtime
  dependency on `supersolid` keeps the feature off and is untouched.

## Example migration (`examples/todomvc_supersolid`)

- `Cargo.toml`: drop the `superui_css_utilities` `[build-dependencies]` entry;
  change the `supersolid` build-dependency to `features = ["utilities"]`.
- `build.rs`: reduce the body to the single `supersolid::build::transpile_dir(UI_DIR)`
  call (plus its doc comment). The explicit HMR check, the `rerun-if-changed`
  loop, and the `write_generated` loop are removed — all now handled inside
  `transpile_dir`.

## Backward compatibility

`superui_css_utilities::write_generated` stays public and unchanged; the runtime
regeneration path (`superui::utilities::regenerate_utilities`) still calls it
directly. This change only adds an additional, opt-in build-time caller.

## Testing

- **Unchanged:** the existing `transpile_dir_impl` unit tests in
  `crates/supersolid/src/build.rs` continue to pass untouched (they exercise the
  pure transpiler and never enable the `utilities` feature).
- **New integration test** (`crates/supersolid`, `required-features =
  ["utilities"]`): create a temp UI dir containing a `.tsx` that uses a known-good
  utility class, call `transpile_dir` (with `CARGO_FEATURE_HMR` unset), and assert
  `<ui_dir>/.superui/build/utilities.generated.css` exists and contains CSS for
  that class. A second case asserts the sheet is still written (header-only) when
  no utility classes are present, so the `@import` never dangles.
- **Example smoke:** `cargo build -p todomvc_supersolid` (feature-driven path)
  produces the generated sheet and the example still builds.

## Documentation / skill updates

- `website/src/docs/concepts/styling.md`: update the build.rs guidance to the
  one-line form and the `features = ["utilities"]` build-dependency.
- `plugins/bevy_superui/skills/supersolid/references/class-utilities.md`: same
  one-line build.rs / feature-flag update. Because this edits the supersolid
  plugin skill, consult the `releasing-crates` skill during implementation to
  determine whether a `supersolid` version bump / release note is warranted for
  the new public feature.
