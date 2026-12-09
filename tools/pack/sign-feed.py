#!/usr/bin/env python3
"""Write SKANPro's update feed, `latest.json` (D-078):

    {"payload": "<JSON as text>", "signature": "<Ed25519, 128 hex digits>"}

The payload names the version and, for one system, the release's address,
size and SHA-256 (`crates/skanpro/src/update.rs` reads it):

    sign-feed.py --key KEY --version 0.4.0 --release SKANPro-Setup.exe \\
        --url https://raw.githubusercontent.com/skan4life/skanpro-releases/main/releases/0.4.0/SKANPro-Setup.exe \\
        --out latest.json

KEY is a file whose one line that is not a comment is the key's seed, 64
hex digits. The real one lives in the project's files and never in a
repository; tests make a key of their own:

    sign-feed.py --new-key test.key      (prints its public half)

The feed is checked against the key before it is written.
"""
import argparse
import hashlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ed25519  # noqa: E402  (the file beside this one)


def read_seed(path):
    with open(path, encoding="utf-8") as f:
        lines = [line.strip() for line in f if line.strip() and not line.lstrip().startswith("#")]
    if len(lines) != 1 or len(lines[0]) != 64:
        sys.exit(f"sign-feed: {path} holds no seed (one line of 64 hex digits)")
    return bytes.fromhex(lines[0])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--new-key")
    parser.add_argument("--key")
    parser.add_argument("--version")
    parser.add_argument("--release")
    parser.add_argument("--url")
    parser.add_argument("--os", default="windows", choices=["windows", "linux", "macos"])
    parser.add_argument("--out")
    args = parser.parse_args()

    if args.new_key:
        seed = os.urandom(32)
        with open(args.new_key, "w", encoding="utf-8") as f:
            f.write("# A throwaway key for tests: it signs feeds nobody else takes.\n" + seed.hex() + "\n")
        print(ed25519.public_key(seed).hex())
        return

    for needed in ("key", "version", "release", "url", "out"):
        if not getattr(args, needed):
            sys.exit(f"sign-feed: --{needed} is needed")
    parts = args.version.split(".")
    if len(parts) != 3 or not all(p.isdigit() for p in parts):
        sys.exit("sign-feed: the version is three numbers, like 0.4.0")
    with open(args.release, "rb") as f:
        release = f.read()
    if release[-8:] != b"SKANPAK1":
        sys.exit(f"sign-feed: {args.release} is not a release (make-setup.py makes one)")
    if not (args.url.startswith("https://") or args.url.startswith("http://127.0.0.1")):
        sys.exit("sign-feed: the release's address must be https (or http://127.0.0.1 for tests)")

    seed = read_seed(args.key)
    public = ed25519.public_key(seed)
    payload = json.dumps(
        {
            "for": "skanpro-update",
            "version": args.version,
            args.os: {"url": args.url, "size": len(release), "sha256": hashlib.sha256(release).hexdigest()},
        },
        ensure_ascii=False,
        separators=(",", ":"),
        sort_keys=True,
    )
    signature = ed25519.sign(seed, payload.encode("utf-8"))
    if not ed25519.verify(public, payload.encode("utf-8"), signature):
        sys.exit("sign-feed: the signature does not check out")
    with open(args.out, "w", encoding="utf-8") as f:
        json.dump({"payload": payload, "signature": signature.hex()}, f, ensure_ascii=False)
        f.write("\n")
    print(f"{args.out}: version {args.version} for {args.os}, {len(release)} bytes, key {public.hex()[:16]}...")


if __name__ == "__main__":
    main()
