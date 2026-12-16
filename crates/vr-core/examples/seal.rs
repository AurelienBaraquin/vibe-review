//! Seals a review folder like the app does: `cargo run -p vr-core --example seal -- <review dir> <out file>`.
//! Prints `<key> <sha256>` (used by the skill's CI tests).

use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("usage: seal <review dir> <out file>"));
    let out = PathBuf::from(args.next().expect("out file"));
    let id = dir
        .file_name()
        .expect("review folder name")
        .to_string_lossy()
        .into_owned();
    let sealed = vr_core::seal::seal_dir(&dir, &id).expect("seal");
    std::fs::write(&out, &sealed.bytes).expect("write");
    println!("{} {}", sealed.key, sealed.sha256);
}
