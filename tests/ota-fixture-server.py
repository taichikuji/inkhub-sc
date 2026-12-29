#!/usr/bin/env python3
"""Loopback-only HTTP fixture for the updater integration test."""
import functools
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import sys

server = ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(
    SimpleHTTPRequestHandler, directory=sys.argv[1]))
Path(sys.argv[2]).write_text(str(server.server_port))
server.serve_forever()
