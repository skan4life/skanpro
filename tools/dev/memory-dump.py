#!/usr/bin/env python3
"""Where each process of the engine keeps its memory, by the engine's own
account: reads the memory-infra dumps that tools/ci/measure-youtube.ps1
leaves (out/<browser>-<round>-dump.jsonl.gz, one DevTools message per
line, Tracing.dataCollected) and prints, dump by dump and process by
process, the size of each of the engine's allocators.

    python3 -I tools/dev/memory-dump.py skanpro-1-dump.jsonl.gz [more ...]
    python3 -I tools/dev/memory-dump.py --depth 2 --process renderer FILE ...

An allocator's size is the sum of its shallowest parts that say a size of
their own ("malloc", "partition_alloc/partitions/buffer", ...); parts that
the engine counts twice (suballocations) are not taken off, so the figures
are for comparing like with like, not for adding up.
"""
import argparse
import gzip
import json
import sys
from collections import defaultdict


def events(path):
    opener = gzip.open if path.endswith('.gz') else open
    with opener(path, 'rt', encoding='utf-8') as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            try:
                message = json.loads(line)
            except ValueError:
                continue
            for event in message.get('params', {}).get('value', []) or []:
                yield event


def size_of(node):
    attr = (node.get('attrs') or {}).get('size')
    if not attr or attr.get('units') != 'bytes':
        return None
    value = attr.get('value')
    try:
        return int(value, 16) if isinstance(value, str) else int(value)
    except (TypeError, ValueError):
        return None


def tops(allocators, depth):
    """name (cut to `depth` parts) -> bytes, from the shallowest sized parts."""
    # (Used with depth 1: the size of each of the engine's allocators.)
    sized = {name: size_of(node) for name, node in allocators.items()}
    sized = {name: size for name, size in sized.items() if size is not None}
    out = defaultdict(int)
    for name, size in sized.items():
        parts = name.split('/')
        # Counted only where no shorter part of the same path has a size.
        if any('/'.join(parts[:i]) in sized for i in range(1, len(parts))):
            continue
        out['/'.join(parts[:depth])] += size
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('files', nargs='+')
    ap.add_argument('--depth', type=int, default=1)
    ap.add_argument('--process', default='', help='only processes whose name holds this (Renderer, GPU, Browser, ...)')
    ap.add_argument('--min', type=float, default=0.5, help='leave out allocators under this many MB')
    args = ap.parse_args()
    for path in args.files:
        names, labels = {}, {}
        dumps = defaultdict(dict)
        order = {}
        for event in events(path):
            pid = event.get('pid')
            if event.get('ph') == 'M':
                if event.get('name') == 'process_name':
                    names[pid] = event.get('args', {}).get('name', '')
                elif event.get('name') == 'process_labels':
                    labels[pid] = event.get('args', {}).get('labels', '')
            elif event.get('ph') == 'v':
                key = event.get('id')
                order.setdefault(key, event.get('ts', 0))
                # A process's dump may come in more than one piece (its
                # totals in one, its allocators in another).
                mine = dumps[key].setdefault(pid, {'process_totals': {}, 'allocators': {}})
                said = event.get('args', {}).get('dumps', {})
                mine['process_totals'].update(said.get('process_totals') or {})
                mine['allocators'].update(said.get('allocators') or {})
        print(f'== {path}')
        for n, key in enumerate(sorted(dumps, key=lambda k: order[k]), 1):
            print(f'-- dump {n} ({"as it was" if n == 1 else "after a collection" if n == 2 else key})')
            for pid, dump in sorted(dumps[key].items(), key=lambda kv: -int((kv[1].get('process_totals') or {}).get('private_footprint_bytes', '0'), 16)):
                name = names.get(pid, '?')
                if args.process and args.process.lower() not in name.lower():
                    continue
                totals = dump.get('process_totals') or {}
                footprint = int(totals.get('private_footprint_bytes', '0'), 16) / 2**20
                resident = int(totals.get('resident_set_bytes', '0'), 16) / 2**20
                print(f'  {name} {pid} {labels.get(pid, "")}: private footprint {footprint:.1f} MB, resident {resident:.1f} MB')
                allocators = dump.get('allocators') or {}
                sized = {name: size_of(node) for name, node in allocators.items()}
                for part, size in sorted(tops(allocators, 1).items(), key=lambda kv: -kv[1]):
                    if size / 2**20 < args.min:
                        continue
                    print(f'      {part:58} {size / 2**20:8.1f} MB')
                    # Its parts that say a size, down to --depth, largest first.
                    def inner(of, level):
                        if level > args.depth:
                            return
                        below = [(name, sz) for name, sz in sized.items() if sz is not None and name.startswith(of + '/') and name.count('/') == level - 1]
                        for name, sz in sorted(below, key=lambda kv: -kv[1]):
                            if sz / 2**20 >= args.min:
                                print(f'      {"  " * (level - 1)}{name:{58 - 2 * (level - 1)}} {sz / 2**20:8.1f} MB')
                                inner(name, level + 1)
                    inner(part, 2)
    return 0


if __name__ == '__main__':
    sys.exit(main())
