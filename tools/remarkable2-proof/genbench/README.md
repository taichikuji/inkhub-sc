# genbench: CPU-only timing of the patched swtcon generator on the reMarkable 2

Measures, on the tablet's Cortex-A7 and into ordinary memory laid out like
the 17-slot fb0 ring, what the InkHub-patched swtcon 0.1.0 generator costs
per full-panel phase, what its strip encoder costs on its own, and what a
prototype encoder that produces eight phases per pass (one LUT word per
pixel per pass, the libqsgepaper transpose) costs on one and two threads.
It opens no device node: no /dev/fb0, no panel, no xochitl interaction,
and it writes nothing. It reads the .wbf named on the command line.

Build on the Max inside the libra2-linux build container with the proof
sources under ~/build/rm2-src (the patched crate at proof-build/swtcon):

    rsync -a tools/remarkable2-proof/genbench/ max:build/rm2-src/genbench/
    ssh max 'docker run --rm --init --memory=12g --env LIBRA2_AS_ROOT=1 \
        --volume "$HOME/build/rm2-src:/rm2" libra2-linux-build:latest \
        bash /rm2/genbench/build.sh'

Products: ~/build/rm2-src/genbench/out/genbench-scalar (stable 1.98.0) and
genbench-neon (the proof's nightly, +neon). Run on the tablet from
/home/root/inkhub-dev/bench with the panel's wbf, a temperature index and a
repeat count:

    ./genbench-neon /var/lib/uboot/<panel>.wbf 8 3

Measured 16 September 2026 (docs/ports/remarkable-2.md records the
numbers): the crate's generator 35 to 37 ms per full-panel Gc16 phase in
both builds; encode_strip alone 13 ms scalar, 22 ms NEON; the eight-phase
prototype 9 to 10 ms per phase on one thread and 5.1 to 5.4 ms on two.
