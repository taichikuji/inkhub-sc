# KOReader inside InkHub

Upstream: KOReader v2026.07.1, AGPL-3.0, with its COPYING and bundled-library
licences retained. Official ARMv7 and aarch64 release archives are pinned in
`tools/remarkable-koreader-assets.py`. No glibc is bundled.

InkHub additions are GPL-2.0-or-later. Corresponding source, exact patches
(strict-context assembly transformations), build scripts and SDK source:
https://github.com/juicecultus/libra2-linuxos/tree/platform-sdk

The native binding is `mainline/src/libra2-launcher2/inkhub-koreader`.
It is built without `remarkable2` or `paper-pure` features: it does not link
the software TCON or the proprietary Qt panel implementation. It calls the
same SDK framebuffer entry point as other supervised applications. RM1 uses
the kernel EPDC; RM2 and Paper Pure use the session's display owner.

The Lua framebuffer keeps private pixels. A synchronous SDK paint copies them
into the panel surface and requests a refresh. A full request always copies
and cleans the whole panel, including blank margins. Partial requests retain
greys; there is no speculative DU/A2 conversion of greyscale content.

InkHub owns sleep, shutdown, networking and updates. The quarter-second Lua
lifecycle check saves settings, closes input, releases the display, then
acknowledges sleep. It blocks the UI until InkHub sends wake, reopens the SDK
display and input, and redraws the page. No KOReader drawing shares memory
with InkHub's sleep cover. SIGTERM goes through KOReader's normal Exit route.
The wrapper forwards signals and supports a bounded KOReader restart.

Settings, history and caches stay under `data/apps/koreader`, both before and
after installation as an InkHub app package. The program itself is replaced
only through InkHub packaging or an explicit development deployment.

Development commands, on the configured build host:

```
bash tools/remote-build.sh -- bash tools/remarkable-koreader-build.sh
bash tools/remote-build.sh -- bash tools/remarkable-koreader-session-build.sh
python3 tools/remarkable-koreader-assets.py aarch64
python3 tools/remarkable-koreader-assets.py armv7
```

These build only the binding and changed session, with the fast profile and
one build job. They do not rebuild KOReader, crengine, the other apps or an OS
image. Assembly is separate and never silently starts a build.

For an app update, assemble into an empty package tree using
`--stage-into PATH --package-tree`, then use `tools/remarkable-package.py`
with kind `app`, id `koreader`, category `Reading`, and the normal trusted
release signing key. The platform is `remarkable-1` for RM1/RM2 and
`remarkable-paper-pure` for aarch64. No test trust key is installed on a tablet.
