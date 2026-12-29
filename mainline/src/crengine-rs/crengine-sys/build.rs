//! Where the archives are, and the order the linker has to see them in.
//!
//! This build script compiles nothing. Round 1 already built crengine-ng, its
//! eight dependencies and the C shim, twice, from
//! `scripts/in-container/build-crengine.sh`; all that is left is to say where
//! they are and in what order, which for a static link is the whole job.
//!
//! The prefix comes from `CRENGINE_PREFIX` and there is no default. A default
//! would be a silent fallback: it would either find the wrong architecture's
//! archives or none at all, and the failure would arrive a thousand lines
//! later as a page of undefined symbols. `mainline/build-crengine-rs.sh` is
//! the script that sets it, and the error below names it.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The archives, in the order `ld` has to meet them.
///
/// A static archive is searched once, left to right, for the symbols that are
/// undefined at the moment the linker reaches it. So every archive must come
/// before the archives it needs, and the order below is that graph flattened:
///
/// * `crengine_shim` calls the engine, and nothing calls the shim.
/// * `crengine-ng` calls all eight of the rest.
/// * `harfbuzz` calls FreeType, through `hb-ft`, because the engine's
///   configure refuses a HarfBuzz that was built without it. FreeType does
///   NOT call HarfBuzz: round 1 built FreeType with `FT_DISABLE_HARFBUZZ=ON`
///   precisely so this edge points one way and the order below can exist at
///   all. `docs/reader/round-1-engine.md` section 3 has the argument.
/// * `freetype` calls libpng (colour bitmap glyphs) and zlib (compressed
///   tables), so both come after it.
/// * `png16` calls zlib, so zlib is last of the nine.
/// * `jpeg`, `fribidi`, `unibreak` and `utf8proc` call nothing here. They sit
///   before zlib only because nothing requires them to sit anywhere else.
///
/// Everything C++ in the list resolves against the toolchain's own static
/// libstdc++, which is added after these, because it is the only place the
/// device's fully static link will find it.
const ARCHIVES: &[&str] = &[
    "crengine_shim",
    "crengine-ng",
    "harfbuzz",
    "freetype",
    "png16",
    "jpeg",
    "fribidi",
    "unibreak",
    "utf8proc",
    "z",
];

fn main() {
    // Naming any rerun-if-changed replaces cargo's default, which is to rerun
    // when anything in the package changes, so this file has to name itself.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CRENGINE_PREFIX");
    println!("cargo:rerun-if-env-changed=CRENGINE_CXX");
    println!("cargo:rerun-if-changed=../../crengine-shim/crengine_shim.h");

    let prefix = match env::var("CRENGINE_PREFIX") {
        Ok(p) if !p.is_empty() => PathBuf::from(p),
        _ => panic!(
            "CRENGINE_PREFIX is not set.\n\
             It must name the staging prefix that scripts/in-container/build-crengine.sh\n\
             filled: /build/reader/prefix-native for a native build, or\n\
             /build/reader/prefix-target for armv7. Both live in the build volume, and\n\
             mainline/build-crengine-rs.sh is the script that sets this and runs cargo\n\
             in the container. Nothing here has a default, on purpose: the wrong prefix\n\
             links the wrong architecture and says so only at the end."
        ),
    };

    let libdir = prefix.join("lib");
    if !libdir.is_dir() {
        panic!(
            "CRENGINE_PREFIX is {}, which has no lib/ directory.\n\
             Run ./mainline/build-crengine.sh first: it builds both prefixes.",
            prefix.display()
        );
    }
    for archive in ARCHIVES {
        let path = libdir.join(format!("lib{archive}.a"));
        if !path.is_file() {
            panic!(
                "{} is missing.\n\
                 The prefix at {} is incomplete. Run ./mainline/build-crengine.sh.",
                path.display(),
                prefix.display()
            );
        }
        // AND THE ARCHIVE ITSELF IS AN INPUT, which is reader round 12's own
        // scar. `cargo:rustc-link-lib=static=` defaults to `+bundle`, so rustc
        // copies these archives INTO this crate's rlib when it builds it, and
        // the final link resolves against that copy. Cargo knows nothing about
        // the files, so a shim rebuilt under the same path leaves a stale copy
        // in a cached rlib, and the binary fails to link against a symbol its
        // prefix plainly has - or, worse, links against an old definition and
        // says nothing at all. Naming them here is what makes a rebuilt engine
        // a rebuilt binding.
        println!("cargo:rerun-if-changed={}", path.display());
    }

    println!("cargo:rustc-link-search=native={}", libdir.display());
    for archive in ARCHIVES {
        println!("cargo:rustc-link-lib=static={archive}");
    }

    // The C++ runtime, static, and found the way round 1's own test found it
    // rather than guessed at: ask the compiler that built the engine where its
    // libstdc++.a is. On the target that is the cross g++, on the bench it is
    // the container's own; the difference between a native and a cross build
    // of this crate is the prefix and this compiler, and nothing else.
    let cxx = cxx_for_target();
    let libstdcxx = print_file_name(&cxx, "libstdc++.a");
    println!(
        "cargo:rustc-link-search=native={}",
        libstdcxx
            .parent()
            .expect("libstdc++.a has no parent directory")
            .display()
    );
    println!("cargo:rustc-link-lib=static=stdc++");

    // AND NOT libgcc_eh, which the brief allowed for and the link turns out
    // not to need. libgcc_eh.a is where a static C++ link usually finds the
    // unwinder that throw and catch run on, and the engine does throw: the
    // shim's whole job is catching it. But rustc links the toolchain's own
    // unwinder into every std binary, before and regardless of anything this
    // script says, so the symbols are already there. Measured rather than
    // assumed, on the cross built example with nothing else changed:
    // arm-linux-gnueabihf-nm finds _Unwind_RaiseException, __cxa_throw and
    // __gxx_personality_v0 all defined in it, and no undefined symbol at all,
    // with and without a -lgcc_eh line, and with panic=abort as well as
    // panic=unwind. So the line is not here. If a later round changes how the
    // reader is linked and the unwinder goes missing, this is the place, and
    // arm-linux-gnueabihf-g++ -print-file-name=libgcc_eh.a is where it lives.

    // Compiled into the crate so a binary can find share/crengine-ng without
    // being told twice. The example uses it for its default data directory.
    println!("cargo:rustc-env=CRENGINE_PREFIX={}", prefix.display());
}

/// Ask a compiler for the absolute path of one of its own libraries.
///
/// `-print-file-name` prints the bare name back when it cannot find the file,
/// so the check below is the difference between a clear error here and an
/// unresolved symbol much later.
fn print_file_name(cxx: &str, file: &str) -> PathBuf {
    let out = Command::new(cxx)
        .arg(format!("-print-file-name={file}"))
        .output()
        .unwrap_or_else(|e| panic!("could not run {cxx}: {e}"));
    if !out.status.success() {
        panic!("{cxx} -print-file-name={file} exited {}", out.status);
    }
    let text = String::from_utf8(out.stdout)
        .unwrap_or_else(|e| panic!("{cxx} printed a path that is not UTF-8: {e}"));
    let path = PathBuf::from(text.trim());
    if path == Path::new(file) || !path.is_file() {
        panic!(
            "{cxx} cannot find {file} (it answered {}).\n\
             The engine is C++ and the link needs the static runtime of the very\n\
             compiler that built it.",
            path.display()
        );
    }
    path
}

/// The C++ compiler that goes with the Rust target being built.
///
/// `CRENGINE_CXX` overrides it. Otherwise the Rust triple is turned into the
/// GNU one the Debian toolchains in the build image use, which is the same
/// name `scripts/in-container/build-crengine.sh` built the archives with.
fn cxx_for_target() -> String {
    if let Ok(cxx) = env::var("CRENGINE_CXX") {
        if !cxx.is_empty() {
            return cxx;
        }
    }
    let target = env::var("TARGET").expect("cargo sets TARGET");
    match target.as_str() {
        // What the reader ships. Debian's hard float cross toolchain, GCC 12,
        // and the compiler round 1 built the armv7 archives with.
        "armv7-unknown-linux-gnueabihf" => "arm-linux-gnueabihf-g++".to_string(),
        // The bench: the container host, where cargo test runs.
        "aarch64-unknown-linux-gnu" => "aarch64-linux-gnu-g++".to_string(),
        "x86_64-unknown-linux-gnu" => "x86_64-linux-gnu-g++".to_string(),
        other => panic!(
            "no C++ compiler is known for the target {other}.\n\
             Set CRENGINE_CXX to the g++ that built the archives in CRENGINE_PREFIX."
        ),
    }
}
