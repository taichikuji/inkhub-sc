#!/usr/bin/env python3
"""minisign-shim.py - minisign's file formats, for the test container only.

THIS IS NOT MINISIGN AND IT NEVER RUNS ON A DEVICE. The device carries the
real thing (BR2_PACKAGE_MINISIGN in the defconfig, static under musl) and
tools/release.sh refuses to sign without the real thing on the Mac. This
exists for one reason: the build container has no minisign package and
docker/Dockerfile is not this round's to change, so tests/78-libra2-update.sh
would otherwise have to stub the verifier out - and a stubbed verifier turns
"bad signature is refused" into an assertion about a stub.

So the crypto here is real. Ed25519 signing and verification are done by
OpenSSL 3.0's own pkeyutl, which is in the container; the prehash is
hashlib.blake2b, which is in Python's standard library. What this file
implements by hand is the FILE FORMAT, transcribed from the published
description at jedisct1.github.io/minisign:

  public key file
      line 1  untrusted comment
      line 2  base64( sig_alg[2]="Ed" || key_id[8] || public_key[32] )

  secret key file (unencrypted, which is what minisign -G -W writes)
      line 1  untrusted comment
      line 2  base64( sig_alg[2]="Ed" || kdf_alg[2] || cksum_alg[2]="B2"
                      || kdf_salt[32] || kdf_opslimit[8] || kdf_memlimit[8]
                      || key_id[8] || secret_key[64] || checksum[32] )
              with kdf_alg all zero meaning "no passphrase", so the last
              three fields are in the clear

  signature file
      line 1  untrusted comment
      line 2  base64( sig_alg[2]="ED" || key_id[8] || signature[64] )
      line 3  trusted comment: <text>
      line 4  base64( global_signature[64] )

  "ED" is the prehashed algorithm and it is minisign's default: the
  signature covers BLAKE2b-512 of the file rather than the file. The global
  signature covers signature[64] || trusted_comment.

The secret key is libsodium's 64 bytes, seed[32] || public_key[32], and the
checksum is BLAKE2b-256 of sig_alg || key_id || secret_key.

Options are the subset the callers use, in minisign's own spelling, clusters
included ("-Vm FILE" is how libra2-update spells it):

  -G -p PUB -s SEC [-W] [-c COMMENT]
  -S -m FILE -s SEC [-x SIG] [-c UNTRUSTED] [-t TRUSTED]
  -V -m FILE -p PUB [-x SIG] [-q]

Exit status 0 on success, 1 on any failure, 2 on usage errors.
"""

import base64
import hashlib
import os
import subprocess
import sys
import tempfile

SIG_ALG_PREHASHED = b"ED"
SIG_ALG_KEY = b"Ed"
KDF_ALG_NONE = b"\x00\x00"
CKSUM_ALG = b"B2"

# The two fixed DER wrappers for a raw Ed25519 key. RFC 8410's OIDs, and the
# only reason they are here is that OpenSSL's CLI will not take a bare 32 byte
# key: it wants a structure.
PKCS8_PREFIX = bytes.fromhex("302e020100300506032b657004220420")
SPKI_PREFIX = bytes.fromhex("302a300506032b6570032100")


def die(msg, code=1):
    print("minisign-shim: %s" % msg, file=sys.stderr)
    sys.exit(code)


def openssl(args, stdin=None):
    return subprocess.run(["openssl"] + args, input=stdin,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def ed25519_public_from_seed(seed):
    with tempfile.NamedTemporaryFile(suffix=".der", delete=False) as f:
        f.write(PKCS8_PREFIX + seed)
        key = f.name
    try:
        r = openssl(["pkey", "-inform", "DER", "-in", key,
                     "-pubout", "-outform", "DER"])
        if r.returncode != 0:
            die("openssl could not derive the public key: %s"
                % r.stderr.decode("utf-8", "replace").strip())
        return r.stdout[-32:]
    finally:
        os.unlink(key)


def ed25519_sign(seed, message):
    with tempfile.NamedTemporaryFile(suffix=".der", delete=False) as f:
        f.write(PKCS8_PREFIX + seed)
        key = f.name
    with tempfile.NamedTemporaryFile(delete=False) as f:
        f.write(message)
        msg = f.name
    try:
        r = openssl(["pkeyutl", "-sign", "-inkey", key, "-keyform", "DER",
                     "-rawin", "-in", msg])
        if r.returncode != 0:
            die("openssl could not sign: %s"
                % r.stderr.decode("utf-8", "replace").strip())
        return r.stdout
    finally:
        os.unlink(key)
        os.unlink(msg)


def ed25519_verify(public, message, signature):
    with tempfile.NamedTemporaryFile(suffix=".der", delete=False) as f:
        f.write(SPKI_PREFIX + public)
        key = f.name
    with tempfile.NamedTemporaryFile(delete=False) as f:
        f.write(message)
        msg = f.name
    with tempfile.NamedTemporaryFile(delete=False) as f:
        f.write(signature)
        sig = f.name
    try:
        r = openssl(["pkeyutl", "-verify", "-pubin", "-inkey", key,
                     "-keyform", "DER", "-rawin", "-in", msg,
                     "-sigfile", sig])
        return r.returncode == 0
    finally:
        os.unlink(key)
        os.unlink(msg)
        os.unlink(sig)


def read_key_file(path, want_lines):
    try:
        with open(path, "r") as f:
            lines = f.read().splitlines()
    except OSError as exc:
        die("cannot read %s: %s" % (path, exc))
    if len(lines) < want_lines:
        die("%s has %d lines and a minisign key or signature has %d"
            % (path, len(lines), want_lines))
    return lines


def b64(data):
    return base64.b64encode(data).decode("ascii")


def unb64(text, path):
    try:
        return base64.b64decode(text.strip(), validate=True)
    except Exception:
        die("%s does not carry valid base64" % path)


def cmd_generate(opts):
    pub_path = opts.get("p")
    sec_path = opts.get("s")
    if not pub_path or not sec_path:
        die("-G needs -p PUBLICKEY and -s SECRETKEY", 2)
    if not opts.get("W"):
        die("this shim only writes unencrypted secret keys, so -W is required", 2)
    for p in (pub_path, sec_path):
        if os.path.exists(p):
            die("%s already exists; refusing to overwrite a key" % p)

    seed = os.urandom(32)
    public = ed25519_public_from_seed(seed)
    key_id = os.urandom(8)
    secret = seed + public
    checksum = hashlib.blake2b(SIG_ALG_KEY + key_id + secret,
                               digest_size=32).digest()

    comment = opts.get("c") or "minisign public key %s" % key_id[::-1].hex().upper()
    with open(pub_path, "w") as f:
        f.write("untrusted comment: %s\n" % comment)
        f.write("%s\n" % b64(SIG_ALG_KEY + key_id + public))
    body = (SIG_ALG_KEY + KDF_ALG_NONE + CKSUM_ALG + b"\x00" * 32
            + b"\x00" * 8 + b"\x00" * 8 + key_id + secret + checksum)
    with open(sec_path, "w") as f:
        f.write("untrusted comment: minisign encrypted secret key\n")
        f.write("%s\n" % b64(body))
    os.chmod(sec_path, 0o600)
    print("The secret key was saved as %s" % sec_path)
    print("The public key was saved as %s" % pub_path)
    return 0


def load_secret(path):
    lines = read_key_file(path, 2)
    raw = unb64(lines[1], path)
    if len(raw) != 158:
        die("%s is not a minisign secret key (%d bytes of payload)"
            % (path, len(raw)))
    if raw[0:2] != SIG_ALG_KEY:
        die("%s is not an Ed25519 minisign key" % path)
    if raw[2:4] != KDF_ALG_NONE:
        die("%s is passphrase protected and this shim cannot open one" % path)
    key_id = raw[54:62]
    secret = raw[62:126]
    checksum = raw[126:158]
    want = hashlib.blake2b(SIG_ALG_KEY + key_id + secret,
                           digest_size=32).digest()
    if checksum != want:
        die("%s fails its own checksum" % path)
    return key_id, secret[:32], secret[32:]


def load_public(path):
    lines = read_key_file(path, 2)
    raw = unb64(lines[1], path)
    if len(raw) != 42:
        die("%s is not a minisign public key (%d bytes of payload)"
            % (path, len(raw)))
    if raw[0:2] != SIG_ALG_KEY:
        die("%s is not an Ed25519 minisign key" % path)
    return raw[2:10], raw[10:42]


def cmd_sign(opts):
    target = opts.get("m")
    sec_path = opts.get("s")
    if not target or not sec_path:
        die("-S needs -m FILE and -s SECRETKEY", 2)
    sig_path = opts.get("x") or (target + ".minisig")
    key_id, seed, public = load_secret(sec_path)

    try:
        with open(target, "rb") as f:
            data = f.read()
    except OSError as exc:
        die("cannot read %s: %s" % (target, exc))

    digest = hashlib.blake2b(data, digest_size=64).digest()
    signature = ed25519_sign(seed, digest)
    trusted = opts.get("t") or ("timestamp:0\tfile:%s"
                                % os.path.basename(target))
    untrusted = opts.get("c") or ("signature from minisign secret key")
    global_sig = ed25519_sign(seed, signature + trusted.encode("utf-8"))

    with open(sig_path, "w") as f:
        f.write("untrusted comment: %s\n" % untrusted)
        f.write("%s\n" % b64(SIG_ALG_PREHASHED + key_id + signature))
        f.write("trusted comment: %s\n" % trusted)
        f.write("%s\n" % b64(global_sig))
    if not opts.get("q"):
        print("wrote %s" % sig_path)
    return 0


def cmd_verify(opts):
    target = opts.get("m")
    pub_path = opts.get("p")
    if not target or not pub_path:
        die("-V needs -m FILE and -p PUBLICKEY", 2)
    sig_path = opts.get("x") or (target + ".minisig")

    key_id, public = load_public(pub_path)
    lines = read_key_file(sig_path, 4)
    raw = unb64(lines[1], sig_path)
    if len(raw) != 74:
        die("%s is not a minisign signature" % sig_path)
    if raw[0:2] != SIG_ALG_PREHASHED:
        die("%s is not a prehashed signature and this shim only makes those"
            % sig_path)
    if raw[2:10] != key_id:
        die("%s was signed by a different key" % sig_path)
    signature = raw[10:74]

    if not lines[2].startswith("trusted comment: "):
        die("%s has no trusted comment" % sig_path)
    trusted = lines[2][len("trusted comment: "):]
    global_sig = unb64(lines[3], sig_path)

    try:
        with open(target, "rb") as f:
            data = f.read()
    except OSError as exc:
        die("cannot read %s: %s" % (target, exc))

    digest = hashlib.blake2b(data, digest_size=64).digest()
    if not ed25519_verify(public, digest, signature):
        die("signature does not verify")
    if not ed25519_verify(public, signature + trusted.encode("utf-8"),
                          global_sig):
        die("the trusted comment signature does not verify")
    if not opts.get("q"):
        print("Signature and comment signature verified")
        print("Trusted comment: %s" % trusted)
    return 0


# Options that take a value, in minisign's own spelling.
WITH_VALUE = set("cmpstx")
FLAGS = set("GSVWqQov")


def parse(argv):
    opts = {}
    mode = None
    i = 0
    while i < len(argv):
        arg = argv[i]
        if not arg.startswith("-") or arg == "-":
            die("unexpected argument: %s" % arg, 2)
        letters = arg[1:]
        j = 0
        while j < len(letters):
            letter = letters[j]
            if letter in "GSV":
                if mode is not None:
                    die("more than one of -G, -S and -V", 2)
                mode = letter
                j += 1
                continue
            if letter in WITH_VALUE:
                rest = letters[j + 1:]
                if rest:
                    opts[letter] = rest
                    j = len(letters)
                else:
                    i += 1
                    if i >= len(argv):
                        die("-%s needs a value" % letter, 2)
                    opts[letter] = argv[i]
                    j += 1
                continue
            if letter in FLAGS:
                opts[letter] = True
                j += 1
                continue
            die("unknown option -%s" % letter, 2)
        i += 1
    return mode, opts


def main(argv):
    mode, opts = parse(argv)
    if mode == "G":
        return cmd_generate(opts)
    if mode == "S":
        return cmd_sign(opts)
    if mode == "V":
        return cmd_verify(opts)
    die("one of -G, -S or -V is required", 2)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
