#!/bin/sh
# Decide display ownership. No partition or bootloader changes.
#
# TWO BOARDS, ONE ORDER, AND THE FINGER COMES FIRST. On the reMarkable 1 the
# override is a key: hold the left page key while it boots. The reMarkable 2
# has no such key (its only button is power, on the snvs node), so the
# override there is a finger held on the glass, read by
# bin/remarkable-boot-touch, and a counter behind it: three InkHub starts in a
# row that never reached a session put stock back by themselves. The session
# clears the counter once a touch has been delivered to it, so the count only
# ever grows when a start did not get that far: a session that drew a perfect
# Home screen whose taps land somewhere else has not got that far either.
#
# ROUND 2 MOVED THE PROBE ABOVE THE STARTUP PREFERENCE, and that is the whole
# shape of this file now: the model, then the payload preconditions, then the
# probe, then the chooser on a held finger, AND ONLY THEN the startup
# preference and the two guards. A held finger is answered before this script
# has read preferences/startup at all, which is why the answer is the same
# from a stock-selected tablet and from an InkHub-selected one, and it is what
# makes the way back INTO InkHub exist without a cable. The preference and the
# counter keep every line of their merged behaviour and lose only their
# position: they are what an ordinary boot, the one nobody is holding, still
# runs.
#
# WHAT THE PROBE ANSWERS, and it is four cases rather than three:
#
#   0  a contact (or a chooser that answered stock): stock, nothing written
#   1  no contact, or a chooser nobody answered: the ordinary boot, which runs
#      the preference and the guards. The second half is 23 September 2026:
#      a contact held at boot that never lifted, and no tap in the question,
#      used to end on stock; the tablet now wakes into its default instead
#      (remarkable/chooser.rs, on_expiry).
#   2  unavailable, and a missing probe with it: stock, nothing written
#   3  the owner chose InkHub on the glass, which only a chooser can answer
#
# AND NO OUTCOME BUT 1 TOUCHES EITHER GUARD FILE. A boot somebody answered by
# hand is the last boot that should spend the counter that exists to overrule
# him, and an operator holding a finger through three boots to reach stock
# must not find he has silently spent it.
set -eu
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
export INKHUB_VENDOR_BRIDGE="${INKHUB_VENDOR_BRIDGE:-$root/bin/remarkable-vendor-bridge}"
state=${INKHUB_STARTUP_STATE:-/run/inkhub-startup}
model_file=${INKHUB_MODEL_FILE:-/proc/device-tree/model}
# Three consecutive starts that never marked a session up.
limit=${INKHUB_BOOT_LIMIT:-3}
# THE SECOND GUARD COUNTS THE LOOP AND NOT THE BOOTS, which is the whole of
# its design and the part that is easy to get wrong: an InkHub selection is
# not a failure, and a guard that counted selections would put a tablet on
# stock after an ordinary afternoon of three good boots.
#
# A loop pass is a selection whose PREVIOUS selection produced no session that
# lived: preferences/session-up missing or older than the last selection. Four
# such passes inside the window and the fifth selection chooses stock. Four
# against the counter's three because the window's first selection has nothing
# to judge and earns nothing: three failed boots and stock at the fourth for
# the counter, four loop passes and stock at the fifth for the window.
#
# And the window AGES OUT, which is what makes the number defensible: a tablet
# put on stock by four short sessions comes back to InkHub by itself at the
# first selection after two hours, with no ssh, no finger and nothing to clear
# by hand.
window_limit=${INKHUB_BOOT_WINDOW_LIMIT:-4}
window_seconds=${INKHUB_BOOT_WINDOW_SECONDS:-7200}
mkdir -p "$state"
# A stale InkHub choice must never survive a failed check.
rm -f "$state/inkhub"
model=$(tr -d '\000' <"$model_file" 2>/dev/null || true)
choice=stock

# THE THREE PAYLOAD PRECONDITIONS, hoisted out of the startup guard because
# they now gate two things rather than one: whether the ordinary branch may
# select InkHub, and whether a chooser answer of InkHub may be honoured. A
# tree with no payload runs no probe and behaves exactly as it always did.
payload_ready() {
    [ -x "$root/bin/remarkable-session" ] &&
    [ -x "$root/bin/libra2-reader" ] &&
    [ -s "$root/build-epoch" ]
}
payload_ok=no
if payload_ready; then payload_ok=yes; fi

# ONE START OF THE reMARKABLE SOFTWARE, AND ONLY ONE. InkHub is the default at
# all times (the operator's ruling of 18 September 2026), and "Restart into
# reMarkable" in Settings asks for a single stock start by writing
# preferences/next-boot. It is consumed here, synced, on the boot it was meant
# for and above everything else, so the start after it comes back to InkHub by
# itself with nothing to undo. It touches neither guard: a start somebody
# asked for is not a failed one.
if [ -f "$root/preferences/next-boot" ]; then
    next=$(cat "$root/preferences/next-boot" 2>/dev/null || true)
    rm -f "$root/preferences/next-boot"
    sync
    if [ "$next" = stock ]; then
        printf 'select: one start of the reMarkable software, asked for from Settings\n' >&2
        printf 'stock\n'
        exit 0
    fi
fi

# THE PROBE, WHICH IS THE FIRST THING THAT RUNS AND THE FIRST THING THAT CAN
# END THE DECISION. Each board requires the probe that belongs to it:
# remarkable-boot-key on 1.0, remarkable-boot-touch on 2.0. A missing probe is
# what it has always been, a reason to choose stock, which is why the status
# starts at 2 and an unknown board never reaches a probe at all.
status=2
if [ "$payload_ok" = yes ]; then
    case "$model" in
    'reMarkable 1.0')
        if [ -x "$root/bin/remarkable-boot-key" ]; then
            "$root/bin/remarkable-boot-key" && status=0 || status=$?
        fi
        ;;
    'reMarkable 2.0')
        if [ -x "$root/bin/remarkable-boot-touch" ]; then
            # The chooser and its picture go together and only when the binary
            # is executable, so a tree without one behaves exactly as a tree
            # before the chooser existed did: a contact is exit 0, which is
            # stock. The asset is passed whether or not it is there, because
            # what a missing asset means is the chooser's to say and not this
            # script's: it prints its line and exits 0.
            if [ -x "$root/bin/remarkable-boot-chooser" ]; then
                "$root/bin/remarkable-boot-touch" \
                    --chooser "$root/bin/remarkable-boot-chooser" \
                    --chooser-asset "$root/chooser.pgm" && status=0 || status=$?
            else
                "$root/bin/remarkable-boot-touch" && status=0 || status=$?
            fi
        fi
        ;;
    esac
fi

# THE 3 ARM SITS OUTSIDE THE MODEL CASE AND IS WRITTEN ONCE, because the
# chooser's codes are the same codes on both boards. It cannot sit above that
# case: the status is produced INSIDE it, boot-key on 1.0 and boot-touch on
# 2.0, so the case that reads the status necessarily comes after the case that
# sets it. The one thing above the model case is the model read itself.
case "$status" in
1)
    # NO CONTACT: the ordinary boot, the one nobody is holding, and the only
    # way into the preference and the guards that exists.
    if [ "$payload_ok" = yes ] &&
       [ -f "$root/preferences/startup" ] &&
       [ "$(cat "$root/preferences/startup")" = inkhub ]; then
        case "$model" in
        'reMarkable 1.0')
            choice=inkhub
            ;;
        'reMarkable 2.0')
            # THE COUNTER, raised here before the session starts and cleared
            # by the session on the first touch it is handed. A session that
            # dies before that, or that cannot be tapped at all, therefore
            # spends the count and hands the tablet back.
            count=0
            # PRESENT AND UNPARSEABLE IS SPENT, which is a reversal of round
            # 1's merged behaviour and not a clarification of it: a counter
            # corrupted by a bad shutdown used to read as "never failed" and
            # the no-ssh way back was gone. Absent is still 0, because a fresh
            # install has no counter and its first InkHub boot must start. The
            # test is -e rather than -s with it: a zero-byte file is precisely
            # what a power cut during the printf below leaves behind, and that
            # power cut is the one the sync a few lines down is for.
            corrupt=no
            if [ -e "$root/preferences/boot-count" ]; then
                count=$(cat "$root/preferences/boot-count")
                case "$count" in *[!0-9]*|'') corrupt=yes; count=$limit ;; esac
            fi
            # JUDGE, THEN TEST, THEN WRITE. Judging is a pure read of
            # boot-window and session-up: T is now, P the previous selection,
            # S the mark a session that lived left behind. A loop pass is S
            # missing or older than P; anything else is a session that ran, so
            # the window is cleared and this selection opens a new one at 0.
            # There is no duration in that test, so neither this board's boot
            # time nor a clock step can arm it.
            now=$(date +%s)
            window_start=$now
            window_count=0
            window_last=
            if [ -s "$root/preferences/boot-window" ]; then
                read -r w_start w_count w_last <"$root/preferences/boot-window" || true
                if [ -n "${w_start:-}" ] && [ -n "${w_count:-}" ] && [ -n "${w_last:-}" ]; then
                    case "$w_start$w_count$w_last" in
                    *[!0-9]*) ;;
                    *)
                        window_start=$w_start
                        window_count=$w_count
                        window_last=$w_last
                        ;;
                    esac
                fi
            fi
            mark=
            if [ -s "$root/preferences/session-up" ]; then
                mark=$(cat "$root/preferences/session-up")
                case "$mark" in *[!0-9]*|'') mark= ;; esac
            fi
            earned=0
            if [ -n "$window_last" ]; then
                # A CLOCK THAT STEPS NEITHER ARMS NOR DISARMS IT. A negative
                # delta and a window older than window_seconds both open a
                # fresh window rather than being carried, so timesyncd's step
                # during a session can neither fill the window early nor make
                # an old one look current.
                if [ "$now" -lt "$window_start" ] ||
                   [ "$((now - window_start))" -gt "$window_seconds" ]; then
                    window_start=$now
                elif [ -z "$mark" ] || [ "$mark" -lt "$window_last" ]; then
                    earned=$((window_count + 1))
                else
                    window_start=$now
                fi
            fi
            # THE FIRST GUARD THAT FIRES ENDS THE DECISION: it prints its own
            # reason line, writes nothing, and the guard after it is not
            # consulted, so exactly one reason line is ever printed.
            if [ "$corrupt" = yes ]; then
                printf 'select: the boot counter is there and is not a number, which is spent; stock selected\n' >&2
            elif [ "$count" -ge "$limit" ]; then
                printf 'select: %s InkHub starts in a row did not reach a session; stock selected\n' \
                    "$count" >&2
            elif [ "$earned" -ge "$window_limit" ]; then
                printf 'select: %s InkHub selections in %s s produced no session that lived; stock selected\n' \
                    "$earned" "$((now - window_start))" >&2
            else
                count=$((count + 1))
                mkdir -p "$root/preferences"
                printf '%s\n' "$count" > "$root/preferences/boot-count"
                printf '%s %s %s\n' "$window_start" "$earned" "$now" \
                    > "$root/preferences/boot-window"
                # SYNCED, because the failure these guards exist for includes
                # a session that hangs rather than exits: no unit failure, no
                # OnFailure, and the only way out is holding the power button.
                # A forced power-off is exactly where an unsynced ext4 write
                # is lost, and the writes at risk are the count and the window
                # this boot was meant to spend.
                sync
                choice=inkhub
            fi
            ;;
        esac
    fi
    ;;
3)
    # THE OWNER CHOSE InkHub ON THE GLASS. It is answered above the startup
    # preference and above both guards, so boot-count and boot-window are not
    # read here, let alone incremented.
    #
    # The payload is re-checked at the moment of honouring rather than trusted
    # from the read taken before the probe ran: the chooser has been alive for
    # up to twenty seconds, the tree lives on /home, and three tests are
    # cheaper than a boot that starts a binary that is not there.
    if payload_ready; then
        # ONE BOOT OF InkHub IS NOT WHAT THE OWNER ASKED FOR, so the
        # preference is written here. It is the exact mirror of the Settings
        # row that writes stock, and without it the way back would be a door
        # that shut again at the next boot. The write is this script's and not
        # the chooser's: the shell already owns $root and already syncs, so
        # there is one writer of that file on this board rather than two.
        if [ ! -f "$root/preferences/startup" ] ||
           [ "$(cat "$root/preferences/startup")" != inkhub ]; then
            mkdir -p "$root/preferences"
            printf 'inkhub\n' > "$root/preferences/startup"
            sync
        fi
        choice=inkhub
    else
        printf 'select: the chooser answered InkHub and the payload is not whole; stock selected\n' >&2
    fi
    ;;
esac
if [ "$choice" = inkhub ]; then : > "$state/inkhub"; fi
printf '%s\n' "$choice"
