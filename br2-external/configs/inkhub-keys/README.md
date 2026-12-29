# The update signing keys

Two minisign public keys live here, `primary.pub` and `reserve.pub`, and
`scripts/in-container/build-p1-image.sh` bakes both into every p1 image at
`/etc/inkhub`. `/usr/sbin/libra2-update` verifies a release manifest against
one of them before it reads a single artefact byte, and refuses the release
if neither matches.

**The secret halves are not here and must never be.** They live on the
release machine at `~/.config/inkhub/keys/primary.key` and `reserve.key`,
mode 0600, passphrase protected, and they have never been on a device.
`tools/release.sh keygen` makes them, once, and writes the two public files
into this directory for committing. The runbook is `docs/releasing.md`.

## Why two

The reserve is not a spare copy of the primary. It is a second key pair with
its own public half, shipped in every image from the first release onwards,
so that the day the primary has to be retired there is already a key on every
device in the field that can sign the release which retires it. An image
carrying one key can only rotate by USB reinstall, on every device, by hand.

## Before keygen has been run

This directory holds no `.pub` files, and that is a state the build says out
loud: `build-p1-image.sh` prints a warning, records `# Update keys: absent`
in `out/p1-manifest.txt`, and the image it makes refuses every release with a
plain reason. It is not a build failure, because a bench image is not a
release. It is a release blocker, and `tools/release.sh stage` refuses too.

## What a public key file looks like

Two lines: an untrusted comment, then 56 characters of base64 carrying the
algorithm, the key id and the 32 byte Ed25519 public key. The build checks
both facts before staging one, because a truncated key file is an image that
silently refuses every update it is offered.
