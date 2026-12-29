# Isolated SVG comparison

Round 87 diagnostic tools, not a production renderer or a general SVG viewer.
Only run the supplied fixtures: the resvg probe uses upstream image resolution
and does not implement the EPUB sandbox/resource budgets needed for integration.
It loads just the font file passed as its third argument. Outputs are 400×400
PGM on white. Its RGB-to-grey coefficients are explicit; pixel equality with the
engine is not an acceptance criterion. The engine probe has no text font setup
because the existing NanoSVG path does not implement SVG text.

Build on Max in the existing OrbStack environment. Use the project's Cargo.lock
as a starting lock for the isolated resvg package to reuse cached dependencies.
The resvg probe needs the ARM linker environment used by the reader build.
The CMake engine probe requires the reader toolchain, CRE_STAGE_PREFIX and
CMAKE_PREFIX_PATH pointing at the target engine staging prefix.

Invocation on Kobo:

    engine-svg-probe INPUT.svg OUTPUT.pgm
    resvg-probe INPUT.svg OUTPUT.pgm /usr/share/fonts/reader/Gelasio/Gelasio-Regular.ttf

Wrap each in the same process wall/CPU/peak-RSS measuring tool. Include startup,
font loading and output in both measurements. Fixtures are authored test data;
the embedded JPEG is a generated colour-band gradient from jpeg_scaled_test.cpp.

Expected geometry: clip is a circle, mask is a square with a circular hole,
css-text includes its lettering, and embedded retains the 3:2 image aspect ratio
inside its square viewport. See docs/plans/round-87-image-pipeline.md for results.
