//! Recompiles the embedded migrations when one is added or renamed.

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
}
