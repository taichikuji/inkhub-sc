"""Synthetic stock printk excerpts. No device or private log required."""
from pathlib import Path
import subprocess
import sys

tool = Path(__file__).resolve().parents[2] / "tools/libra2-b-nickel.py"
cold = "<6>[   12.01] [_lm3630a_set_FL-1123] led A c=5,b=0, led B c=7,b=149\n"
on = "[ 12.02] _lm3630a_set_FL():FL PWR[ON] \n"
off = on.replace("ON", "OFF")
zero = cold.replace("5,b=0", "0,b=0").replace("7,b=149", "0,b=0")
warm = cold.replace("b=0", "b=148").replace("b=149", "b=0")
bank = off.replace("_lm3630a_set_FL", "lm3630a_bank_a_update_status")


def check(log, valid=False):
    result = subprocess.run([sys.executable, "-B", tool], input=log, text=True,
                            capture_output=True)
    assert (result.returncode == 0) == valid, result.stderr
    assert "private" not in result.stdout + result.stderr
    if not valid:
        assert not result.stdout
    return result.stdout


sample = cold + on
report = check("private\n" + sample + zero + off + warm + on + bank +
               cold.replace("b=0", "b=3") + on + bank.replace("OFF", "ON"), True)
assert "Direct ON=3 OFF=1 | bank callbacks ON=1 OFF=1" in report
assert "A-first=2 B-only=1 cold-20-code matches=1 subminimum banks=1" in report
for bad in ("", bank, on, cold + "private\n" + on, sample + on, sample + cold + off,
            zero + on, sample.replace("c=5", "c=31"), sample.replace("149", "256"),
            sample.replace("149", "0"), sample + "private FL PWR[ON]"):
    check(bad)
print("Nickel log fixtures passed")
