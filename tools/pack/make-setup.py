#!/usr/bin/env python3
"""Make a SKANPro release (D-078): the program, then Shield's data pack as a
gzipped tar, then the pack's length (8 bytes, little-endian) and the mark
SKANPAK1. On Windows the file is SKANPro-Setup.exe: run, it installs; the
updater fetches the same file. `crates/skanpro/src/pack.rs` reads it.

    make-setup.py PROGRAM SHIELD_DIR OUT [--pad N]

--pad adds N zero bytes to the end of the program (Windows ignores bytes
after an exe's image): the tests make a release whose program differs from
the one installed, to see that an update replaced it.

The tar is the same for the same files: sorted names, no times, no owners.
"""
import argparse
import gzip
import hashlib
import io
import os
import struct
import sys
import tarfile

MARK = b"SKANPAK1"


def pack(shield_dir):
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as tar:
        for folder, dirs, files in os.walk(shield_dir):
            dirs.sort()
            for name in sorted(files):
                path = os.path.join(folder, name)
                relative = os.path.relpath(path, shield_dir).replace(os.sep, "/")
                info = tarfile.TarInfo(relative)
                info.size = os.path.getsize(path)
                info.mode = 0o644
                info.mtime = 0
                info.uid = info.gid = 0
                info.uname = info.gname = ""
                with open(path, "rb") as f:
                    tar.addfile(info, f)
    out = io.BytesIO()
    with gzip.GzipFile(fileobj=out, mode="wb", compresslevel=9, mtime=0) as gz:
        gz.write(raw.getvalue())
    return out.getvalue()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("program")
    parser.add_argument("shield")
    parser.add_argument("out")
    parser.add_argument("--pad", type=int, default=0)
    args = parser.parse_args()
    if not os.path.isfile(os.path.join(args.shield, "resources.json")):
        sys.exit(f"make-setup: {args.shield} is not Shield's data pack (no resources.json)")
    with open(args.program, "rb") as f:
        program = f.read()
    if program[-16:][8:] == MARK:
        sys.exit("make-setup: the program is a release already")
    program += b"\0" * args.pad
    data = pack(args.shield)
    release = program + data + struct.pack("<Q", len(data)) + MARK
    with open(args.out, "wb") as f:
        f.write(release)
    digest = hashlib.sha256(release).hexdigest()
    print(f"{args.out}: {len(release)} bytes (program {len(program)}, pack {len(data)}), sha256 {digest}")


if __name__ == "__main__":
    main()
