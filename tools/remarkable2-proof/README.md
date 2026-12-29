# reMarkable 2 display-proof candidates

Sources for bench step 2 of the reMarkable 2 port (docs/ports/remarkable-2.md,
"Display proof candidates"). Nothing here runs on the tablet by itself; the
runner is tools/remarkable2-display-proof.sh.

- `build-in-container.sh`: what tools/remarkable2-proof-build.sh runs inside
  the libra2-linux build container on the Max. Builds the three binaries
  (all on the pinned stable 1.98.0 and the Debian cross gcc; the nightly
  NEON build of 16 September is gone, the crate's NEON strip encoder is
  only a test oracle now), runs the crate tests on the host, checks each
  product with `file` and runs the refusals and the CPU-only bench under
  qemu-arm-static against a fake sysfs.
- `swtcon-0.1.0-proof.patch`: the changes to yobert/swtcon 0.1.0 (MIT
  label, treated as GPL-3.0 as a derivative of timower/rM2-stuff libs/swtcon)
  that the provenance section asked for before it drives a panel, and the
  generator rewrite after run pat2: temperature with the rails up and the
  2 C offset, no fallback table, blank on shutdown and drop, a bounded init
  table, a row-base parameter, the committed fb geometry re-checked, a
  drain that never pans while blanked; a generator that encodes eight
  phases per pass over the rect (one table word per pixel, an 8x8 2-bit
  transpose per strip, staged whole-line writes into the write-combined
  ring, the columns split over two threads), a ring that pans every
  published slot including the last, and a detector that counts the
  neutral frames the panel actually got (pan-to-pan periods, a pan error,
  a generator that stalls past the budget) and parks and blanks beyond
  --allow-misses; per-thread SCHED_FIFO for the vsync and generator
  threads; a `mock` module with the in-memory ring the tests and the
  bench use. Third revision (after the safety review of the second): the
  driver never clears a pending frame-done status and a pan issued after
  an unacknowledged boundary returns at once without scanning its slot,
  so every message opens with structural pans to slot 16 until one has
  waited for a boundary (at most two), a data pan that returns in under
  1000 us is charged as a lost phase, the mock ring models the status bit
  (a boundary clock from the unblank) with tests that phase 1 reaches the
  ring after an unblank and that a stale pan is a miss, and the raw
  sy7636a reading must fall in a caller's window (the pattern passes
  1 to 50 C) before the init clear. The crate itself is not in the
  repository; the build applies the patch to the crates.io tarball under
  ~/build/rm2-src on the Max.
- `pattern/`: remarkable2-pattern, our stage program on the patched crate
  (white, ramp with border and corner marker, marker, Du box, Glf box).
  Refuses unless the model, fb0 geometry, wbf, hwmon, fb0 holders and the
  rails read as recorded; needs --i-am-at-the-panel to drive; blanks on
  exit, on SIGTERM, SIGINT and SIGHUP, and when the miss budget is
  exceeded; the raw temperature with the rails up must be 1 to 50 C.
  `--bench-encode` is the CPU-only dry run of the pacing (the real
  threads against the in-memory ring paced at the panel tick with the
  frame-done status modelled, a synthetic 38-phase table, no device
  node): the supervisor runs it before it stops xochitl. The timing line
  prints the shortest data pan and the count of stale data pans; on the
  device the first is at least 1000 us and the second 0. SCHED_FIFO 98
  for the vsync thread, 49 for the generator and its worker (below the
  tablet's kernel irq threads at 50).
- `remarkable2-fb-neutral.c`: the static helper for the SIGKILL case: park
  on slot 16 (rewriting it with the zero pan buffer if it carries drive
  commands) and FB_BLANK_POWERDOWN.
- `qsgepaper-test-CMakeLists.txt`, `qsgepaper-test-toolchain.cmake`: build
  rM2-stuff's qsgepaper-test (the 2026 C++ swtcon, the reference) with the
  Debian cross compiler, statically, NEON intrinsics kernel.
- `qsgepaper-test-proof.patch`: applied to a copy of rM2-stuff's
  libs/swtcon and tools/swtcon-test before that build. swtcon_init prints
  the raw sy7636a reading taken with the rails up after the priming
  unblank and the offset value the updates drive with, and refuses (panel
  left blanked, nullptr) when the raw reading is 0 or outside 1 to 50 C,
  before the startup flash; the test program prints the temperature again
  before every case and skips the case on the same window, handles
  SIGTERM, SIGHUP, SIGINT and SIGPIPE by finishing through swtcon_shutdown
  (which blanks) with exit 130, polls stdin instead of blocking in getchar,
  and writes stdout unbuffered.
- `run-stage.sh`: the device-side supervisor. Started on the tablet with
  setsid and nohup by the runner; owns the start accounting (every start
  of xochitl.service in the last 600 s of this boot, ours or not: the
  journal's Started lines by uptime, NRestarts, a boot start the journal
  may miss; a session is refused at two or more, so that ours makes at
  most two and two crash restarts still fit under StartLimitBurst=4;
  run/starts is our own record), the bench, the xochitl stop, the rails check
  (five samples of rails-state.sh diffed against rails.expected), then
  the plan: candidates in order (`--plan "pattern:white,ramp cxx:case-1"`),
  the pattern's --check-only, one process per stage under a watchdog
  (SIGTERM at --stage-timeout, SIGKILL 15 s later), the ok/stop wait
  between stages (run/ack, bounded by --ack-timeout), between candidates
  a clean exit, the neutral helper, nobody holding /tmp/epd.lock (a
  flock, read from /proc and left in place), no leftovers, no fb0 holder
  and the rails at rest, and on every exit path the
  recovery: kill what is left, remarkable2-fb-neutral, sleep, xochitl
  restarted (and recorded) unless something still holds /dev/fb0. Status
  in run/status, everything else in run/ID.log, all under this directory
  on the device; it writes nothing anywhere else.
- `rails-state.sh`: the one definition of the rails: SDOE, GDOE, EPD_VCOM,
  vcom, every regulator the sy7636a provides or supplies, and the
  sy7636a's power_good, fault state and vcom, as a sorted key=value list.
  Both the supervisor and the runner compare it to `rails.expected` with
  diff, by name, in any order.
- `rails.expected`: the recorded rest pattern of this unit (16 September
  2026, xochitl idle): SDOE, EPD_VCOM and vcom disabled, GDOE enabled,
  power_good OFF, no fault event, vcom -1270 mV. The runner's --dry-run
  writes it on the first read-only pass (or with --record-rails); it is
  pushed with the binaries and covered by SHA256SUMS.
- `rails.thermal.expected`: the same unit during the kernel's epd-thermal
  poll, which enables vcom for about a second every 30 s to read the
  temperature (power_good ON, SDOE and EPD_VCOM still off; measured
  16 September at 4 Hz over 90 s, and it continues with xochitl
  stopped). Every rest check names a sample that matches it and retakes
  the sample; only a state matching neither file refuses.

- `genbench/`: the CPU-only timing tool of 16 September (the analysts'
  measurement of the first generator: 35 to 37 ms per full-panel phase,
  and the eight-phase prototype at 5 ms on two threads); not part of the
  proof build, kept for the record and built by its own build.sh.

Products land in out/remarkable2-proof/ with FILE.txt, MANIFEST.txt and
SHA256SUMS (which also covers run-stage.sh, rails-state.sh and
rails.expected); tools/remarkable2-proof-push.sh copies them to
/home/root/inkhub-dev/proof/ on the tablet and checks the sums there.
