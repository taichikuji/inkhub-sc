# Shared keyboard, Notes and input refresh, 25 September 2026

Development changes installed on Kobo Libra 2, reMarkable 1, reMarkable 2 and
Paper Pure. This is not a published firmware release. This report supersedes
the keyboard layout and title behaviour in [the 24 September report](keyboard-editor-2026-09-24.md).

## User-visible changes

Notes titles are separately editable from the header and stored in quoted YAML
front matter. The body editor no longer repeats the title or changes it from
the first body line. Title Save/Cancel, body editing, autosave and annotation
export markers are retained. Imported leading H1 titles are hidden from the
body without changing the original file merely by opening it. A font-metrics
mismatch in the read view caused clipped heading glyphs; metrics now come from
the font actually used to draw them.

The shared keyboard has four staggered rows with Shift and Backspace beside
the third row, number/symbol and accent pages, and a bottom row for space,
punctuation and Return. Undo/Redo, Copy/Paste and selection sit above Notes'
keyboard. Terminal adds its own control/navigation strip. Reader annotations,
search, Files rename, Listen search and launcher fields use this same keyboard.
No Apple artwork, fonts or implementation was copied.

## Rendering changes

The READY 4 vendor display bridge initially mapped FAST to Animation mode 2.
Physical testing then found unacceptable ghosting on Paper Pure when Pomodoro
digits changed and Notes text was deleted. The replacement bridge on Paper
Pure and RM2 accepts FAST for protocol compatibility but uses content mode 4
for every update. Checksums, snapshot ownership, input batching and display
wake locks remain enforced. The user confirmed that ghosting was gone on 25 September 2026.

The shared `typing` path compares rendered pixels, copies changed row spans
through explicit monochrome zones, and submits one frame per input batch.
Unchanged artwork and grey pixels outside those zones retain their values.
Full transitions still restore the entire surface. Sixteen-tone covers are
unchanged. Calculator, Pomodoro and the remaining native interactive apps use
this shared damage path; games retain their existing greys outside declared
fast zones. Blocks, Minesweeper and Solitaire combine their previously separate
inside/outside submissions. No third-party KOReader implementation was changed.

Pomodoro needs fresh software composition: partial rendering of its vector
paths changed antialiased ring pixels even when only the countdown changed.
A regression test reproduces that failure with a reused rendering buffer and
passes with fresh composition. Only actual pixel changes are then sent to the
panel. Changes to the ring itself still use greyscale.

## Device evidence and limits

The following measurements describe the **rejected animation-mode candidate**,
not the release candidate with content refreshes restored. They must not be
used as release performance claims. The replacement Paper Pure helper logged
partial queue drains around 430–457 ms during initial Calculator use; this is
an observation, not a controlled comparison.

These measurements are **vendor refresh queue drain times**, not optical
settling time or an end-to-end tap-to-visible guarantee. Samples are development
bench observations, not a controlled public product benchmark.

| Device and operation | Before | After |
| --- | --- | --- |
| Paper Pure Notes typing | 20 partial updates, median 435 ms | 43 FAST updates, median 193 ms |
| RM2 Notes typing | 13 partial updates, median 787 ms | 28 FAST updates, median 364.5 ms |
| Paper Pure Calculator | 12 partial updates, median 434.5 ms | 12 FAST updates, median 187 ms |
| RM2 Pomodoro adjustment | 6 partial updates, median 779 ms | 6 FAST updates, median 360 ms |

Pure Reader annotation input used FAST at 186–196 ms after its first 279 ms
update; search used 185–194 ms after its first 283 ms update. Terminal used FAST
at 177–201 ms, and the on-screen keyboard successfully entered and ran `echo hi`.
Pure and RM2 final Notes typing traces contained no input-to-submission warnings
above 250 ms. That diagnostic excludes later panel queue drain.

Pure, RM2 and Kobo passed title Cancel/Save, body preservation/refocus, a virtual
hardware keyboard sequence of 30 characters at 10 characters per second without
loss or reordering, touch typing, and Undo/Redo. RM1 passed touch editing and
title cancellation; its kernel lacks uinput, so no virtual keyboard result is
claimed for it. No physical Bluetooth keyboard or Type Folio was attached.
Kobo and RM1 have no comparable vendor queue timing in this bench. Kobo had a
366 ms diagnostic during a screen/title transition, not the typing sequence.
The original Paper Pure note was preserved and checked by SHA-256.

Reader ordinary page turns and third-party apps were not benchmarked in this
round. These results do not establish that one device's physical panel is
universally faster than another. They do establish removable software delays
on both Paper Pure and RM2.

## Verification and deployment

Targeted tests: shared keyboard/physical input, changed-pixel batching and grey
preservation, platform bridge protocol, Notes storage/editing, Calculator,
Fiveletters and Pomodoro. Notes portrait/landscape preview checks passed.
Only fast builds for touched binaries and app images were used, not a full
firmware build. Device transfers were checked by hash. Files previews also check accent glyph
coverage and white lettering on a pressed key, including the monochrome copy
into the display surface. Both labels were confirmed on Paper Pure.

Release packaging carries the matching display helper in each signed runtime,
so OTA and fresh installation use the same launcher/display protocol.

Kobo's approximately 238 MiB system filesystem needed RAM staging and a brief
launcher pause to replace its larger running binary. Its separate books/apps
partition had ample space. The update left about 24 MiB free on the system
partition; documents and caches were not removed to make room. Other app
updates used their existing card images. No old development installation copies
were retained.

Raw screenshots, queue traces and local device identifiers are retained only in
the ignored `out/typing-fix` bench directory, not committed as public content.
