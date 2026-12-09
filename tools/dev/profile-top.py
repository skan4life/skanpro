#!/usr/bin/env python3
"""Where a page's processor time went, from a profile that
tools/ci/measure-youtube.ps1 kept (out/<browser>-<round>-profile.json.gz:
the engine's answer to Profiler.stop).

    python3 -I tools/dev/profile-top.py skanpro-1-profile.json.gz [rows]

Prints the time in all, then the time by script (an empty address is a
script the program put into the page, or one the page wrote inline), then
the functions that took the most time themselves, each with its script
and line. Run it with -I: the profile is data from a CI machine.
"""
import gzip
import json
import sys
from collections import defaultdict


def load(path):
    opener = gzip.open if path.endswith(".gz") else open
    with opener(path, "rt", encoding="utf-8") as f:
        answer = json.load(f)
    return answer["result"]["profile"]


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    profile = load(sys.argv[1])
    rows = int(sys.argv[2]) if len(sys.argv) > 2 else 25
    nodes = {node["id"]: node for node in profile["nodes"]}
    own = defaultdict(float)  # node id -> ms
    for node_id, delta in zip(profile["samples"], profile["timeDeltas"]):
        own[node_id] += delta / 1000.0
    total = sum(own.values())
    by_script = defaultdict(float)
    by_function = defaultdict(float)
    for node_id, ms in own.items():
        frame = nodes[node_id]["callFrame"]
        url = frame.get("url", "")
        name = frame.get("functionName") or "(anonymous)"
        if name.startswith("(") and not url:
            by_script[name] += ms
        else:
            by_script[url or "(no address)"] += ms
        by_function[(name, url, frame.get("lineNumber", -1) + 1)] += ms
    span = (profile["endTime"] - profile["startTime"]) / 1e6
    print(f"{span:.1f} s profiled, {total:.0f} ms sampled")
    busy = total - by_script.get("(idle)", 0.0)
    print(f"busy (not idle): {busy:.0f} ms = {100 * busy / (span * 1000):.1f} % of one core")
    print("\nby script, ms:")
    for url, ms in sorted(by_script.items(), key=lambda item: -item[1])[:rows]:
        print(f"  {ms:9.1f}  {url[:110]}")
    print("\nfunctions by their own time, ms:")
    for (name, url, line), ms in sorted(by_function.items(), key=lambda item: -item[1])[:rows]:
        where = (url.rsplit("/", 1)[-1] or "(no address)")[:50]
        print(f"  {ms:9.1f}  {name[:40]:40}  {where}:{line}")


if __name__ == "__main__":
    main()
