#!/usr/bin/env python3
"""Check the shipped engine's difficulty commands and a real opening reply."""
import argparse
import os
import re
import selectors
import subprocess
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("engine")
parser.add_argument("--runner")
args = parser.parse_args()
command = ([args.runner] if args.runner else []) + [args.engine, "--xboard"]
child = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT)
selector = selectors.DefaultSelector()
selector.register(child.stdout, selectors.EVENT_READ)
pending = b""
depths = set()
ready = False
moved = False
deadline = time.monotonic() + 45

def send(text):
    child.stdin.write(text.encode())
    child.stdin.flush()

try:
    send("xboard\nprotover 2\n")
    while time.monotonic() < deadline and not moved:
        if not selector.select(timeout=1):
            continue
        chunk = os.read(child.stdout.fileno(), 4096)
        if not chunk:
            break
        pending += chunk
        while b"\n" in pending:
            raw, pending = pending.split(b"\n", 1)
            line = raw.decode(errors="replace").strip()
            print(line, flush=True)
            if "Invalid move" in line or "Illegal move" in line:
                raise RuntimeError("The engine rejected an app command: " + line)
            if line == "feature done=1" and not ready:
                ready = True
                send("new\nforce\ndepth 1\nst 1\ndepth 3\nst 4\ndepth 6\nst 12\ndepth 1\nst 1\n")
            depth = re.fullmatch(r"Search to a depth of (\d+)\.", line)
            if depth:
                depths.add(int(depth[1]))
                if depths == {1, 3, 6} and int(depth[1]) == 1:
                    send("usermove e2e4\ngo\n")
            if re.match(r"^(move|My move is :) *[a-h][1-8][a-h][1-8]", line):
                moved = True
    if depths != {1, 3, 6} or not moved:
        raise RuntimeError(f"Incomplete engine check: depths={depths}, opening reply={moved}")
finally:
    if child.poll() is None:
        send("quit\n")
        try:
            child.wait(timeout=5)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait()
    selector.close()
print("All three depths accepted; legal-coordinate opening reply received.")
