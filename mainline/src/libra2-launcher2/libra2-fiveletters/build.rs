// Compile ui/fiveletters.slint and embed the fonts with it.
//
// Embedding is not a preference: the p1 rootfs is a static musl Buildroot
// image with no fontconfig and no font tree, so anything the UI does not carry
// itself does not exist at runtime.
//
// ONE ROOT, AND IT IS THIS CRATE'S. Until round 50 one build script compiled
// every root in the tree and `slint::include_modules!()` expanded to the LAST
// of them, so this app's binary carried the whole launcher UI as well as its
// own. Each crate now compiles the one root it draws, and `src/fiveui.rs`
// is what reaches it.

fn main() {
    let config = slint_build::CompilerConfiguration::new()
        // The software renderer wants glyphs rendered ahead of time; this is
        // the mode that bakes them in rather than needing a font backend.
        .embed_resources(slint_build::EmbedResourcesKind::EmbedForSoftwareRenderer);

    slint_build::compile_with_config("ui/fiveletters.slint", config)
        .expect("failed to compile ui/fiveletters.slint");
}
