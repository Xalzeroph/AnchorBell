# Windows development

Install the repository-pinned Rust toolchain with rustup. On Windows, use an available MSVC toolchain or the GNU toolchain with a matching MinGW linker on PATH. Build from the repository root with `cargo build --workspace --locked --bins`. Cargo uses a single target directory; use CARGO_TARGET_DIR to relocate it to a non-system drive when required. The prebuilt Windows release does not require Cargo.
