//! Pre-transpile this example's `.tsx` to `.superui/build/*.js` and generate the
//! class-utilities sheet for wasm / no-HMR native builds. Runs on the HOST; both
//! steps skip under `--features hmr` (that build uses the live asset-time path).
fn main() {
    supersolid::build::transpile_dir("assets/ui/todomvc_supersolid");
}
