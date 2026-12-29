#!/usr/bin/env bash
# The payload's data files and its one third-party server, out of the
# build volume and into out/remarkable-payload-assets.
#
# Six things, none of which any other tools/remarkable-*.sh produced
# before this script existed. The first four the reMarkable 1 tree has
# been carrying since round 1 by hand; the last two are this board's own:
#
#   fonts/            the UI crate's Noto and Droid faces, the six reading
#                     families in a directory each (Gelasio, Literata,
#                     SourceSerif4, CrimsonPro, ZillaSlab, Cabin, as the
#                     Kobo image carries them), plus the
#                     full Noto Sans Math and Noto Sans Symbols 2 under
#                     fonts/fallback/. Those two are NOT duplicated in
#                     the font root: crengine adds every newly registered
#                     face to its fallback chain, so a face in both
#                     places is offered as a reading face
#                     (docs/ports/remarkable-1.md, "fonts/").
#   engine-data/      crengine's own data, the stylesheets and hyph/,
#                     out of the target prefix the engine shim installs.
#   dictionary/       the bundled StarDict WordNet, generated here from
#                     the WordNet source in the build volume so that it
#                     is a build product rather than a file somebody
#                     copied once.
#   dufs              the static file server behind Connect over Wi-Fi,
#                     pinned in mainline/tools/sources.lock and fetched
#                     into the volume by mainline/tools/fetch.sh.
#   splash.pgm        the InkHub splash at 1404x1872, which the session
#                     puts on the glass as its very first drive: this
#                     board has no controller until the session's own
#                     TCON is up, so nothing else can.
#   chooser.pgm       the boot chooser's frame at the same size, from the
#                     same generator: two tiles, InkHub above and
#                     reMarkable below, and the sentence under the pair.
#                     The selector draws it when a finger is held on the
#                     glass at power-on.
#
# Every input is checked before it is used and every failure says which
# command puts it there. Nothing here touches a device.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
mkdir -p out
in_container --root -- bash -ec '
    set -euo pipefail
    out=/out/remarkable-payload-assets
    ui=/repo/mainline/src/libra2-launcher2/libra2-ui/fonts
    rm -rf "$out"
    mkdir -p "$out/fonts/fallback" "$out/engine-data" "$out/dictionary"

    # The reading faces, minus Noto Sans Symbols 2: the full face goes
    # under fallback/ below, and the root must not carry it twice.
    for face in "$ui"/*; do
        case "$(basename "$face")" in
        NotoSansSymbols2-*) continue ;;
        esac
        install -m 644 "$face" "$out/fonts/"
    done
    for face in NotoSansMath-Regular.ttf NotoSansSymbols2-Regular.ttf; do
        if [ ! -f "/build/reader/fonts/fallback/$face" ]; then
            echo "payload-assets: /build/reader/fonts/fallback/$face is not in the build volume; run mainline/reader/fetch.sh" >&2
            exit 1
        fi
        install -m 644 "/build/reader/fonts/fallback/$face" "$out/fonts/fallback/"
    done
    install -m 644 /repo/mainline/reader/NotoSansMath-OFL.txt \
                   /repo/mainline/reader/NotoSansSymbols2-OFL.txt "$out/fonts/fallback/"

    # THE SIX READING FACES, one directory per family, exactly as the Kobo
    # image carries them under /usr/share/fonts/reader (docs/reader/
    # round-10-fonts.md): Gelasio for Georgia, Literata, Source Serif 4
    # and Crimson Pro for Amasis and Malabar, Zilla Slab for Caecilia,
    # Cabin for Avenir Next and Gill Sans. Until 17 September 2026 the
    # payload carried only the Noto faces of the UI crate, so on the tablets
    # the Font settings list named six families the tree did not have and
    # every book fell back to Noto Serif; a Kobo owner has the stock faces
    # on the card as well, and a reMarkable has nothing but what this
    # payload brings. The files are the ones mainline/reader/sources.lock
    # pins, fetched by mainline/reader/fetch.sh into the build volume; the
    # reader scans a family directory the same way on every board
    # (libra2-reader/src/fonts.rs, the scan of subdirectories).
    for family in Gelasio Literata SourceSerif4 CrimsonPro ZillaSlab Cabin; do
        if [ ! -d "/build/reader/fonts/$family" ] || [ -z "$(ls -A "/build/reader/fonts/$family")" ]; then
            echo "payload-assets: /build/reader/fonts/$family is not in the build volume; run mainline/reader/fetch.sh" >&2
            exit 1
        fi
        install -d "$out/fonts/$family"
        install -m 644 "/build/reader/fonts/$family"/* "$out/fonts/$family/"
    done

    # crengine data, from the prefix tools/remarkable-engine.sh installs
    # into and the reader links against.
    if [ ! -d /build/reader/prefix-target/share/crengine-ng ]; then
        echo "payload-assets: /build/reader/prefix-target/share/crengine-ng is not in the build volume; run tools/remarkable-engine.sh" >&2
        exit 1
    fi
    cp -a /build/reader/prefix-target/share/crengine-ng/. "$out/engine-data/"
    find "$out/engine-data" -type d -exec chmod 755 {} +
    find "$out/engine-data" -type f -exec chmod 644 {} +

    if [ ! -d /build/reader/src/wordnet ]; then
        echo "payload-assets: /build/reader/src/wordnet is not in the build volume; run mainline/reader/fetch.sh" >&2
        exit 1
    fi
    python3 /repo/tools/wordnet-to-stardict.py --wordnet /build/reader/src/wordnet \
        --out "$out/dictionary" --quiet
    chmod 644 "$out"/dictionary/*

    if [ ! -x /build/tools/bin/dufs ]; then
        echo "payload-assets: /build/tools/bin/dufs is not in the build volume; run mainline/tools/fetch.sh" >&2
        exit 1
    fi
    install -m 755 /build/tools/bin/dufs "$out/dufs"

    # THE SPLASH, composed for THIS panel. On the reMarkable 2 there is no
    # controller until the software TCON inside the session is up, about
    # 9.8 s into the boot, so nothing can be on the glass before then and the
    # session draws this itself as its first frame. The Kobo image generates
    # the same asset at 1264x1680 in scripts/in-container/build-p1-image.sh;
    # both panels get one composition centred on their own size, and a
    # picture of the wrong panel is refused rather than stretched.
    python3 /repo/tools/gen-splash.py --repo /repo --panel 1404x1872 \
        --asset "$out/splash.pgm"
    chmod 644 "$out/splash.pgm"

    # THE CHOOSER FRAME, composed for the same panel by the same generator.
    # NO APOSTROPHES in this block: it is all one single-quoted string.
    # Round 2 deliverable 1: a finger held on the glass at power-on asks which
    # system to start instead of selecting stock by itself, and this is the
    # question. It is drawn by bin/remarkable-boot-chooser, which the boot
    # probe execs, and a missing or wrong-sized file makes that program answer
    # stock without driving the panel at all: its picture IS the question, so a
    # blank fifteen seconds would be asking somebody something he cannot see.
    # That is why the deploy manifest names it too, where the absence is met
    # on the build host months before the glass.
    python3 /repo/tools/gen-splash.py --repo /repo --panel 1404x1872 \
        --chooser-asset "$out/chooser.pgm"
    chmod 644 "$out/chooser.pgm"

    # Said out loud, because these are the files nothing used to count.
    printf "payload-assets: fonts %s files in %s families, fallback %s, engine-data %s, dictionary %s\n" \
        "$(find "$out/fonts" -maxdepth 1 -type f | wc -l)" \
        "$(find "$out/fonts" -mindepth 1 -maxdepth 1 -type d ! -name fallback | wc -l)" \
        "$(find "$out/fonts/fallback" -type f | wc -l)" \
        "$(find "$out/engine-data" -type f | wc -l)" \
        "$(find "$out/dictionary" -type f | wc -l)"
    sha256sum "$out/dufs" "$out"/dictionary/wordnet.dict "$out/splash.pgm" "$out/chooser.pgm"
'
