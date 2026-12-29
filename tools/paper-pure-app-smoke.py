#!/usr/bin/env python3
"""Open one catalogue app, capture its first stable frame and return normally.

Bench helper for the verified 1404x1872 portrait layout. Start on Home or
My Apps, with no modal open. Does not exercise destructive app controls.
"""
import argparse
import os
from pathlib import Path
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
SSH = ['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5', '-o',
       'UserKnownHostsFile=/private/tmp/inkhub-paper-pure-known-hosts', '-i',
       os.environ.get('LIBRA2_KEY', str(Path.home() / '.ssh/libra2_ed25519')), 'root@10.11.99.1']
CASES = {
    'pomodoro': (410, 1560, 'libra2-pomodoro'),
    'stats': (245, 480, 'libra2-stats'),
    '2048': (570, 480, 'libra2-2048'),
    'blocks': (570, 750, 'libra2-blocks'),
    'chess': (570, 1020, 'libra2-chess'),
    'fiveletters': (570, 1290, 'libra2-fiveletters'),
    'minesweeper': (570, 1560, 'libra2-minesweeper'),
    'solitaire': (570, 480, 'libra2-solitaire'),
    'sudoku': (570, 750, 'libra2-sudoku'),
}


def tap(x, y):
    subprocess.run(['python3', str(ROOT / 'tools/paper-pure-tap.py'), str(x), str(y)], check=True)
    time.sleep(1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('app', choices=CASES)
    args = parser.parse_args()
    category, row, binary = CASES[args.app]
    tap(877, 1800)
    tap(category, 188)
    if args.app in ('solitaire', 'sudoku'):
        tap(1325, 1644)
    tap(450, row)
    subprocess.run(SSH + [f'pidof {binary}'], check=True)
    time.sleep(2)
    subprocess.run(SSH + ['/home/root/inkhub-dev/bin/remarkable-session --shot'], check=True)
    output = ROOT / 'out/paper-pure' / f'app-smoke-{args.app}.pgm'
    subprocess.run(['scp', '-O', *SSH[1:-1],
                    'root@10.11.99.1:/run/inkhub-startup/shot.pgm', str(output)], check=True)
    subprocess.run(['python3', str(ROOT / 'tools/fb2png.py'), str(output),
                    str(output.with_suffix('.png')), '--pgm'], check=True)
    tap(130, 76)
    # A normal Back must release the app and its display claim.
    for _ in range(10):
        if subprocess.run(SSH + [f'pidof {binary}'], stdout=subprocess.DEVNULL).returncode == 1:
            print(f'{args.app}: opened, captured, exited normally', flush=True)
            return
        time.sleep(0.5)
    raise RuntimeError(f'{binary} did not exit after Back')


if __name__ == '__main__':
    main()
