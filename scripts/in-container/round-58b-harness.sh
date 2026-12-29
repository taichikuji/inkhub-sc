#!/usr/bin/env bash
#
# Round 58b's own harness run, INSIDE the build container.
#
# The three that this round moved and that need a container: the reader's own
# hit test, the engine's contract test and the reader's app test. They are
# separate scripts run by ./test.sh in the ordinary way; this exists so one
# remote build can run all three and bring back one log, because the machine
# that has the container is not the machine this round is written on
# (tools/remote-build.sh, 6 September 2026).
#
# NOTHING here touches a device.
set -uo pipefail

work=/build/58b
mkdir -p "${work}"

cd /repo/mainline/src/libra2-launcher2 || exit 1
export CARGO_HOME=/cargo
export PATH=/usr/local/cargo/bin:${PATH}

echo "===== hittest"
# `--features harness` since 1dd6e2c: hittest and preview are behind it so
# that an integration test does not compile an 18.5 GB rustc it never runs.
cargo run --offline --locked --quiet -p libra2-hittest --features harness --bin hittest >"${work}/hittest.txt" 2>&1
hit=$?
grep -E "WANT|checks|FAIL" "${work}/hittest.txt" | tail -20

echo "===== 89-crengine.sh"
/repo/tests/89-crengine.sh >"${work}/89.txt" 2>&1
eng=$?
grep -E "FAIL|passed," "${work}/89.txt" | tail -20

echo "===== 89c-reader.sh"
/repo/tests/89c-reader.sh >"${work}/89c.txt" 2>&1
rdr=$?
grep -E "FAIL|passed," "${work}/89c.txt" | tail -20

echo "===== exits: hittest ${hit}, 89 ${eng}, 89c ${rdr}"
[ "${hit}" -eq 0 ] && [ "${eng}" -eq 0 ] && [ "${rdr}" -eq 0 ]
