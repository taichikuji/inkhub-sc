#!/usr/bin/env bash
#
# tools/ubootenv.sh is the tool phase 2 would use to change how this device
# boots, so it is tested harder than anything else added this round.
#
# The environment images here are synthesised from the layout documented in
# docs/kernel-boot-experiments.md section 2, by a python helper that does not
# share a line of code with the tool. If both agree, the format is right for a
# reason rather than by coincidence. The real dump in backups/recon is
# gitignored and is not available inside the container, so it is not used.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=/dev/null
. "${REPO}/layout.conf"

tool="${REPO}/tools/ubootenv.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT

heading "the tool's built-in defaults match layout.conf"

assert_eq "default offset is UBOOT_ENV_OFFSET" "$((UBOOT_ENV_OFFSET))" \
	"$(sed -n 's/^DEFAULT_OFFSET=//p' "${tool}")"
assert_eq "default size is UBOOT_ENV_LENGTH" "$((UBOOT_ENV_LENGTH))" \
	"$(sed -n 's/^DEFAULT_SIZE=//p' "${tool}")"

# mkenv.py OUT OFFSET SIZE [KEY=VALUE...] - build an environment image the way
# Kobo's U-Boot writes one: CRC-32 of the payload little endian, then NUL
# terminated records sorted by key, then NUL padding. Deliberately an
# independent implementation of the same specification.
cat >"${tmp}/mkenv.py" <<'PY'
import binascii, sys
out, offset, size = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
pairs = sorted(sys.argv[4:])
data = b"".join(p.encode() + b"\0" for p in pairs)
data += b"\0" * (size - 4 - len(data))
crc = binascii.crc32(data) & 0xffffffff
block = crc.to_bytes(4, "little") + data
with open(out, "wb") as f:
    f.write(b"\0" * offset)
    f.write(block)
PY

# The \${...} below are U-Boot's own variable references, stored literally in
# the environment. They are escaped so this shell does not expand them.
vars=(
	"baudrate=115200"
	"bootcmd=mmc dev \${mmcdev};if run loadimage; then run mmcboot; fi; "
	"bootdelay=1"
	"console=ttymxc0"
	"loadaddr=0x80800000"
	"mmcargs=setenv bootargs console=\${console},\${baudrate} rootwait rw no_console_suspend "
	"mmcdev=0"
)

python3 "${tmp}/mkenv.py" "${tmp}/env.bin" 0 8192 "${vars[@]}"
python3 "${tmp}/mkenv.py" "${tmp}/card.img" "$((UBOOT_ENV_OFFSET))" 8192 "${vars[@]}"

heading "reading a well formed environment"

assert_ok "verify accepts a good block" \
	"${tool}" verify --from "${tmp}/env.bin" --offset 0

out="$("${tool}" dump --from "${tmp}/env.bin" --offset 0 2>/dev/null)"
assert_eq "dump returns every record" "7" "$(printf '%s\n' "${out}" | wc -l | tr -d ' ')"
assert_contains "dump keeps a value containing spaces and braces" "${out}" \
	"bootcmd=mmc dev \${mmcdev};if run loadimage; then run mmcboot; fi; "
assert_eq "records come back sorted, as hexport_r wrote them" \
	"baudrate=115200" "$(printf '%s\n' "${out}" | head -1)"

assert_eq "get returns one value verbatim" "0x80800000" \
	"$("${tool}" get loadaddr --from "${tmp}/env.bin" --offset 0 2>/dev/null)"
assert_refuses "get refuses a variable that is not there" \
	"${tool}" get nosuchvar --from "${tmp}/env.bin" --offset 0

heading "reading it out of a whole card image, at the real offset"

assert_ok "the default offset finds the block in a card image" \
	"${tool}" verify --from "${tmp}/card.img"
assert_eq "and reads the same value" "0" \
	"$("${tool}" get mmcdev --from "${tmp}/card.img" 2>/dev/null)"

heading "a round trip is byte identical"

# Setting a variable to the value it already has must reproduce the input
# block exactly: same records, same order, same padding, same CRC. This is the
# assertion that proves the format understanding, and it is the same check
# that was run by hand against the real dump from the device.
"${tool}" set bootdelay=1 --from "${tmp}/env.bin" --offset 0 \
	--to "${tmp}/rt.bin" 2>/dev/null
if cmp -s "${tmp}/env.bin" "${tmp}/rt.bin"; then
	pass "re-encoding an unchanged environment reproduces it byte for byte"
else
	fail "a no-op round trip changed the block"
fi

heading "changing the environment"

"${tool}" set "bootdelay=3" "newvar=hello world" --from "${tmp}/env.bin" \
	--offset 0 --to "${tmp}/changed.bin" 2>/dev/null
assert_eq "the changed value is readable back" "3" \
	"$("${tool}" get bootdelay --from "${tmp}/changed.bin" --offset 0 2>/dev/null)"
assert_eq "a new variable with a space survives" "hello world" \
	"$("${tool}" get newvar --from "${tmp}/changed.bin" --offset 0 2>/dev/null)"
assert_ok "the changed block's CRC verifies" \
	"${tool}" verify --from "${tmp}/changed.bin" --offset 0
assert_eq "nothing else moved" "8" \
	"$("${tool}" dump --from "${tmp}/changed.bin" --offset 0 2>/dev/null | wc -l | tr -d ' ')"

python3 "${tmp}/mkenv.py" "${tmp}/expect.bin" 0 8192 "${vars[@]//bootdelay=1/}" \
	"bootdelay=3" "newvar=hello world" 2>/dev/null
"${tool}" unset console --from "${tmp}/env.bin" --offset 0 \
	--to "${tmp}/less.bin" 2>/dev/null
assert_eq "unset removes exactly one record" "6" \
	"$("${tool}" dump --from "${tmp}/less.bin" --offset 0 2>/dev/null | wc -l | tr -d ' ')"
assert_refuses "unset refuses a variable that is not there" \
	"${tool}" unset nosuchvar --from "${tmp}/env.bin" --offset 0 --to "${tmp}/x.bin"

"${tool}" build "bootcmd=run stuff" "bootdelay=1" --to "${tmp}/fresh.bin" 2>/dev/null
assert_ok "a block built from nothing verifies" \
	"${tool}" verify --from "${tmp}/fresh.bin" --offset 0
assert_eq "and holds only what it was given" "2" \
	"$("${tool}" dump --from "${tmp}/fresh.bin" --offset 0 2>/dev/null | wc -l | tr -d ' ')"

heading "a bad CRC is refused, because U-Boot would discard the block"

cp "${tmp}/env.bin" "${tmp}/bad.bin"
printf 'X' | dd of="${tmp}/bad.bin" bs=1 seek=100 count=1 conv=notrunc 2>/dev/null

assert_refuses "verify refuses a corrupt block" \
	"${tool}" verify --from "${tmp}/bad.bin" --offset 0
assert_refuses "dump refuses a corrupt block" \
	"${tool}" dump --from "${tmp}/bad.bin" --offset 0
assert_refuses "get refuses a corrupt block" \
	"${tool}" get bootdelay --from "${tmp}/bad.bin" --offset 0
assert_refuses "set refuses to build on a corrupt block" \
	"${tool}" set bootdelay=2 --from "${tmp}/bad.bin" --offset 0 --to "${tmp}/y.bin"

if err="$("${tool}" verify --from "${tmp}/bad.bin" --offset 0 2>&1)"; then
	fail "verify accepted a corrupt block"
else
	assert_contains "and says both checksums" "${err}" "computed"
fi

if out="$("${tool}" dump --from "${tmp}/bad.bin" --offset 0 --ignore-crc 2>/dev/null)"; then
	assert_contains "--ignore-crc reads it anyway" "${out}" "baudrate=115200"
else
	fail "--ignore-crc did not read a corrupt block"
fi
err="$("${tool}" dump --from "${tmp}/bad.bin" --offset 0 --ignore-crc 2>&1 >/dev/null)"
assert_contains "--ignore-crc says so, loudly" "${err}" "CRC mismatch"

heading "phase 1 writes no devices"

# /dev/null is a character device, which is exactly the class of thing the
# tool must refuse to write to. Every write path goes through the same guard.
for verb in "set bootdelay=2" "unset console" "build a=b"; do
	# shellcheck disable=SC2086
	if "${tool}" ${verb} --from "${tmp}/env.bin" --offset 0 --to /dev/null \
		>/dev/null 2>&1; then
		fail "${verb%% *} wrote to a device node"
	else
		pass "${verb%% *} refuses a device node as --to"
	fi
done
err="$("${tool}" build a=b --to /dev/null 2>&1 || true)"
assert_contains "and says why" "${err}" "never writes to a device"

heading "input the format cannot hold is refused, not mangled"

assert_refuses "a value containing a newline" \
	"${tool}" build "$(printf 'a=one\ntwo')" --to "${tmp}/z.bin"
assert_refuses "an argument that is not KEY=VALUE" \
	"${tool}" build notakeyvalue --to "${tmp}/z.bin"
assert_refuses "an empty key" \
	"${tool}" build "=value" --to "${tmp}/z.bin"
assert_refuses "an environment that does not fit" \
	"${tool}" build "big=$(head -c 300 /dev/zero | tr '\0' 'x')" \
	--size 128 --to "${tmp}/z.bin"
assert_refuses "a source file that is too short" \
	"${tool}" verify --from "${tmp}/mkenv.py" --offset 0
assert_refuses "a non-numeric offset" \
	"${tool}" verify --from "${tmp}/env.bin" --offset zero
assert_refuses "an unknown option" \
	"${tool}" verify --from "${tmp}/env.bin" --offset 0 --wat
assert_refuses "an unknown command" "${tool}" frobnicate

heading "both CRC-32 backends exist and agree"

# The awk backend is the one that will run on the device in phase 2, where
# there is no python3. Debian's default awk is mawk, which has no bitwise
# operators, so the tool has to find gawk; that search is part of what is
# being tested here.
for backend in awk python3; do
	if LIBRA2_CRC32="${backend}" "${tool}" build "bootcmd=run stuff" "bootdelay=1" \
		--to "${tmp}/crc-${backend}.bin" >/dev/null 2>&1; then
		pass "the ${backend} CRC-32 backend works"
	else
		fail "the ${backend} CRC-32 backend failed"
	fi
done
if [ -f "${tmp}/crc-awk.bin" ] && [ -f "${tmp}/crc-python3.bin" ]; then
	if cmp -s "${tmp}/crc-awk.bin" "${tmp}/crc-python3.bin"; then
		pass "the two backends produce identical blocks"
	else
		fail "the two backends disagree, so one of them is wrong"
	fi
fi
assert_refuses "an unknown backend name is refused" \
	env LIBRA2_CRC32=magic "${tool}" build a=b --to "${tmp}/z.bin"

finish
