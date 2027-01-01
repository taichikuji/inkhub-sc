#!/usr/bin/env python3
"""Count stock PCB 101 lamp requests in an existing driver log, offline."""
import re
import sys

# Kobo GPL lm3630a_bl.c, _lm3630a_set_FL and the two bank callbacks.
PREFIX = re.compile(r"^(?:<\d+>)?\s*(?:\[\s*\d+(?:\.\d+)?\]\s*)?")
REQUEST = re.compile(
    r"\[_lm3630a_set_FL-\d+\] led A c=(\d{1,3}),b=(\d{1,3}), led B c=(\d{1,3}),b=(\d{1,3})"
)
POWER = re.compile(r"(_lm3630a_set_FL|lm3630a_bank_[ab]_update_status)\(\):FL PWR\[(ON|OFF)\]")


def summarize(lines):
    direct_on = direct_off = bank_on = bank_off = 0
    a_first = b_only = cold_codes = low = 0
    previous = None
    for line in lines:
        msg = PREFIX.sub("", line.strip())
        request = REQUEST.fullmatch(msg)
        event = POWER.fullmatch(msg)
        if request:
            previous = tuple(map(int, request.groups()))
            if max(previous) > 255:
                raise SystemExit("Invalid stock request byte")
            continue
        if event:
            source, state = event.groups()
            if source != "_lm3630a_set_FL":
                bank_on += state == "ON"
                bank_off += state == "OFF"
            elif previous is None:
                raise SystemExit("Missing adjacent stock request")
            elif state == "OFF":
                if any(previous):
                    raise SystemExit("Unexpected nonzero OFF request")
                direct_off += 1
            else:
                ca, a, cb, b = previous
                # b3de817 established both selectors in 1..30 on this unit.
                if not (1 <= ca <= 30 and 1 <= cb <= 30 and (a or b)):
                    raise SystemExit("ON outside observed B selector or brightness bounds")
                direct_on += 1
                a_first += a != 0
                b_only += a == 0
                cold_codes += (a, b) == (0, 149)
                low += sum(1 <= code <= 3 for code in (a, b))
        elif "FL PWR[" in msg or "[_lm3630a_set_FL-" in msg:
            raise SystemExit("Unrecognized stock light record")
        previous = None  # Never pair across intervening lines.
    if not direct_on:
        raise SystemExit("No direct ON requests found")
    print(f"Direct ON={direct_on} OFF={direct_off} | bank callbacks ON={bank_on} OFF={bank_off}")
    print(f"Direct ON codes: A-first={a_first} B-only={b_only} cold-20-code matches={cold_codes} subminimum banks={low}")
    print("Software requests only. Silent resumes, actual LED load and OVP are unobserved.")


if __name__ == "__main__":
    summarize(sys.stdin)
