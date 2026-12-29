# LocalSend core for InkHub

Vendored from https://github.com/localsend/localsend, tag v1.18.2,
commit af0416be50770a97760f7070684bc667b759a15c, packages/core.
Apache-2.0; the upstream licence is LICENSE in this directory.

Only discovery/http/multicast features are enabled. No Flutter runtime or WebRTC.
Local modification: http/server/mod.rs adds start_with_address so the receiver
binds to the Wi-Fi IPv4 address, without exposing a wildcard IPv6 listener.
The original start_with_port retains its behavior for upstream tests.
Exact crate dependencies are pinned in the InkHub workspace Cargo.lock.
The JSON control-body collector is limited to 1 MiB on this memory-constrained
reader; file bodies remain streamed and are not subject to that limit.
