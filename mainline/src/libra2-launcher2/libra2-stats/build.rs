// Compile ui/stats.slint and embed the fonts with it.
//
// Embedding is not a preference: the p1 rootfs is a static musl Buildroot
// image with no fontconfig and no font tree, so anything the UI does not carry
// itself does not exist at runtime.
//
// ONE ROOT, AND IT IS THIS CRATE'S, which is round 50's arrangement: each
// crate compiles the one root it draws and `src/statsui.rs` is what reaches
// the generated module.

fn main() {
    let config = slint_build::CompilerConfiguration::new()
        // The software renderer wants glyphs rendered ahead of time; this is
        // the mode that bakes them in rather than needing a font backend.
        .embed_resources(slint_build::EmbedResourcesKind::EmbedForSoftwareRenderer);

    slint_build::compile_with_config("ui/stats.slint", config)
        .expect("failed to compile ui/stats.slint");
}
