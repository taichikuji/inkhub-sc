# The PXP WFE register tables

Round 19b, first half. `docs/plans/round-19b-pxp-tables.md` is the brief;
`docs/display-parity/pxp-survey.md` section 4 phase B is why.

The i.MX6SLL's PXP builds the EPDC working buffer in hardware, on the block
the vendor calls WFE_B and drives as its "WFE-A" pass. Nothing about that
block is publicly documented beyond a handful of enable bits. What does exist
is NXP's own GPL-2.0 driver, `drivers/dma/pxp/pxp_dma_v3.c`, which programs it
with about 460 register writes across a handful of functions, and the register
header those writes are built from, `regs-pxp_v3.h`.

`extract.py` reads both, in the build container, and emits
`mainline/src/pxp-tables/pxp_wfe_v3p_tables.h` plus the same content as JSON.
Nothing in the output was typed by a person and nothing was worked out by
hand: every constant is the vendor's own expression compiled by the host `gcc`
against the vendor's own header, and every value that depends on the update
comes across as source text with the identifiers it needs listed beside it.

## What these tables are not

They are a **replay**, not a decode.

- The stage muxes (`HW_PXP_WFE_B_STAGE1_MUX0` through `STAGE3_MUX*`) and the
  5x6 LUT tables are the WFE engine's microcode. We know the bit patterns the
  vendor writes. We do not know what they mean. Item 133 already recorded that
  gap and it is untouched here.
- The ALU_B instruction words are likewise carried, not understood.
- Nothing was corrected. Where a value looks odd, it is written down below
  with the expression beside it and left alone.
- The tables are not proof of anything about the silicon. They are proof of
  what the vendor's driver writes. Turning that into "matches the silicon we
  are copying" is the read-back cross-check the survey describes: after one
  update on a stock unit, `devmem` the 0x20f0000 block read only and compare
  the latched values against the constant tables.

## Regenerating

```
./tools/pxp-tables/regen.sh
```

The work happens inside the build container, because the vendor sources live
in the `libra2-linux-build` docker volume at `/build/kernel-src` and the
extractor needs a C compiler. Nothing is written to the volume and nothing
touches a device.

The output is deterministic: same two input files in, same bytes out.
`tests/88-pxp-tables.sh` regenerates and diffs byte for byte, checks the md5s
recorded in the header still match the files in the volume, and checks every
offset in the tables against the header. It skips rather than fails when the
volume has no vendor tree in it.

## What came out

Counts are `__raw_writel` calls that the compiler actually sees, in source
order, with the preprocessor resolved (`NIGHT_MODE` is `#define`d at
`pxp_dma_v3.c:62`, so its `#ifdef` branches are taken and its `#ifndef`
branches are not; `CONFIG_REAGLD_ALGO_CHECK` is not a Kconfig symbol anywhere
in the vendor tree, so its `#ifdef` branch is dropped).

"const" is an unconditional write whose value is a compile-time constant.
"guarded" is a write whose value is constant but which the vendor makes only
under an `if`; the condition is recorded with it. "slots" are writes whose
value depends on the update.

| function | writes | const | guarded | slots | reads |
|---|---|---|---|---|---|
| `pxp_wfe_a_configure_v3p` | 205 | 205 | 0 | 0 | 0 |
| `pxp_wfe_a_process_v3p` | 24 | 3 | 2 | 19 | 1 |
| `pxp_lut_cleanup_multiple_v3p` | 4 | 0 | 2 | 2 | 0 |
| `pxp_wfe_b_configure` | 182 | 182 | 0 | 0 | 4 |
| `pxp_wfe_b_process` | 31 | 0 | 14 | 17 | 0 |
| `pxp_histogram_enable` | 3 | 2 | 0 | 1 | 0 |
| `pxp_histogram_status_report` | 0 | 0 | 0 | 0 | 2 |
| `pxp_collision_detection_enable` | 3 | 2 | 0 | 1 | 0 |
| `pxp_collision_status_report` | 0 | 0 | 0 | 0 | 7 |
| `pxp_histogram_disable` | 1 | 1 | 0 | 0 | 0 |
| `pxp_collision_detection_disable` | 1 | 1 | 0 | 0 | 0 |
| `pxp_lut_status_set_v3p` | 2 | 0 | 0 | 2 | 2 |
| `pxp_lut_status_clr_v3p` | 2 | 0 | 0 | 2 | 2 |
| **total** | **458** | **396** | **18** | **44** | **18** |

Only one write accessor appears in any of these functions, `__raw_writel`, and
only one read accessor, `__raw_readl`. The vendor writes through two names for
the same mapping, `pxp->base` and the file-scope `pxp_reg_base`; the
collision-detection pair uses the second, everything else the first.

Nothing was left unclassified. Every write is const, guarded const or a slot,
and no write in any of these functions sits inside a loop.

## Against the counts the survey predicted

The survey's numbers were counted by eye off the source, so where they differ
the difference is explained from the source rather than smoothed over.

**`pxp_wfe_a_configure_v3p`: survey 204, found 205.** The survey's breakdown
was "189 writes to `HW_PXP_WFE_B_*`, 8 to `HW_PXP_WFB_ARRAY_*`, 7 to
`HW_PXP_ALU_B_*`". Those three counts are exactly right. The 205th is the
single `HW_PXP_WFB_FETCH_CTRL` write at `:2339`, which the breakdown's three
prefixes do not cover.

**`pxp_wfe_a_process_v3p`: survey 25 writes, found 24.** The 25th accessor
call in that function is a read, not a write: `v = __raw_readl(pxp->base +
HW_PXP_WFE_B_STORE_CTRL_CH1)` at `:3047`, the load half of the
read-modify-write that clears `CH_EN` when the pass is detection only. It is
in the `_reads` table.

**`pxp_wfe_b_configure`: survey 190, found 182.** 190 is the count of
`__raw_writel` occurrences in the line range without resolving `NIGHT_MODE`.
Two conditionals inside the function have both branches in the file: the
`#ifndef NIGHT_MODE` at `:3123` (5 writes, not compiled) against its `#else`
(5 writes, compiled), and the `#ifdef NIGHT_MODE` at `:3325` (3 writes,
compiled) against its `#else` (3 writes, not compiled). 190 - 5 - 3 = 182.

**`pxp_wfe_b_process`: 31.** The survey gave no figure for this one. There are
33 `__raw_writel` occurrences in the range: one is inside a
`/* ... */`-commented block at `:3760`, and one is in the
`#ifdef CONFIG_REAGLD_ALGO_CHECK` branch that is never compiled.

**The brief's round numbers hold.** "About 230 register writes" for the
working-buffer build is 205 + 24 = 229. "About 190 more" for REAGL is 182 + 31
= 213, of which 182 are the static configuration.

## Four functions the brief did not name

The brief lists nine functions. Four more are in the tables, and here is why
each one is:

- `pxp_histogram_disable` and `pxp_collision_detection_disable`. The brief
  points at "the IRQ handler around 1654" as where to find the HIST helpers.
  That call site is four calls, not two: the two status reports and then these
  two disables (`pxp_dma_v3.c:1654-1660`). Replaying the status read without
  the disable leaves HIST_A and HIST_B enabled with their counters uncleared
  going into the next update.
- `pxp_lut_status_set_v3p` and `pxp_lut_status_clr_v3p`. Phase B of the survey
  names "`pxp_luts_activate/deactivate` (the 64-bit LUT bitmaps the engine
  reads through WFE_B SW regs)" as part of the register set. Those two
  functions are loops with no register access of their own; these are the two
  that do the writing, one bit at a time, through
  `HW_PXP_WFE_B_STG1_8X1_OUT0_0/_1`.

## Things worth a second look, written down rather than fixed

**An offset the register header does not name.**
`pxp_lut_cleanup_multiple_v3p` writes to `HW_PXP_WFE_B_STG1_8X1_OUT1_0 + 0x4`
and `HW_PXP_WFE_B_STG1_8X1_OUT1_1 + 0x4`, that is 0x2114 and 0x2124. Neither
is a named `HW_PXP_*` value in `regs-pxp_v3.h`. `OUT1_0` is at 0x2110 and
`OUT1_1` at 0x2120, a 0x10 stride, which is NXP's usual quad of
base/SET/CLR/TOG at +0/+4/+8/+0xc, so 0x2114 is almost certainly the SET alias
of `OUT1_0`, and the write is "set these LUT-clean bits" rather than "replace
them". That reading is inference from the stride, not from the header, and the
tables record the raw offset either way. The test asserts every offset is a
header value plus a literal displacement, which is what makes this visible
rather than invisible.

**HIST_B enable and disable disagree about `PIXEL_OFFSET`.**
`pxp_histogram_enable` writes `BF_PXP_HIST_B_CTRL_PIXEL_OFFSET(8)`;
`pxp_histogram_disable` writes `PIXEL_OFFSET(4)` in the same register, with
`CLEAR(1)` and `ENABLE(0)`. HIST_A uses 24 in both its enable and its disable.
Since the disable also clears and disables, the offset field probably does not
matter there, but the asymmetry is the vendor's, not ours.

**Item 133's entry format is confirmed on the V3P path.** Item 133 read the WB
entry layout off `pxp_wfe_a_configure`, the V3 (7D) function. The V3P function
assigns the same five field spans to different `WFB_ARRAY_PIXELn_MASK`
registers: V3 uses PIXEL0 for bits 0-3, PIXEL1 for 4-7, PIXEL3 for 8-9, PIXEL4
for 10-15 and PIXEL2 for the update byte's 4-7; V3P uses PIXEL0, PIXEL1,
PIXEL2, PIXEL3 for the four working-buffer spans and PIXEL4 for the update
byte. Same spans, same `BUF_SEL` sense, different operand slots. Nothing in
item 133 needs revising, and the entry format now has a witness on the
function this device actually runs.

**One helper call is not in the tables.** `pxp_wfe_b_configure` calls
`pxp_sram_init(pxp, WFE_B, (u32)active_matrix_data_8x8, 64)` at `:3091`, which
loads 64 entries of a static array into the engine's SRAM through
`HW_PXP_INIT_MEM_CTRL` and `HW_PXP_INIT_MEM_DATA[_HIGH]`. That is a data
upload in a loop, not a register table, so it is recorded as a call in the
generated header rather than expanded. The kernel half of round 19b has to
carry `active_matrix_data_8x8` and the loop across; a table of two SRAM data
registers written 64 times would be worse than the loop. `pxp_wfe_a_configure_v3p`
similarly tail-calls `pxp_lut_cleanup_multiple` through `devdata`, which is
`pxp_lut_cleanup_multiple_v3p` on this SoC and is in the tables in its own
right.

## How the extractor decides

- **A write is `__raw_writel(VALUE, BASE + HW_PXP_REG [+ literal])`.** Any
  other destination shape is a hard error, not a skip. The accessor names are
  discovered from the source and reported in the generated header; an accessor
  outside the tool's allowlist is a hard error too.
- **A value is constant** when every identifier in it is a macro defined in
  `regs-pxp_v3.h` (or a kernel integer type, so a cast does not disqualify
  it). Otherwise it is a slot, and the identifiers that are not header macros
  are listed as its dependencies.
- **Constants are compiled, never evaluated.** All of them go into one C
  translation unit that includes `regs-pxp_v3.h`, built with the host `gcc`
  under `-Wall -Werror` and run once. If it does not compile, the tool fails.
- **Order is preserved exactly**, because the vendor's sequence is the
  contract. Every entry carries its `seq`, its source line and its register
  name, so a replay can put the slots back where the vendor puts them.
- **Conditional compilation is resolved explicitly.** Every preprocessor name
  the file tests is either `#define`d in the file or listed in the tool's
  `CONDITIONALS` table with a stated reason. An unknown name is a hard error,
  so a new vendor drop cannot be resolved by accident.
- **Guards are carried.** A write the vendor makes only under an `if` is
  emitted as a slot with the condition text, even when its value is a
  constant, and the compiled constant is in the comment beside it.
