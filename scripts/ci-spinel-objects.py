#!/usr/bin/env python3
"""The store of binaries unchanged Spinel trees compiled to (tests/support/emit_and_run.rs `objects`), between runs."""

import argparse
import os
import shutil
import sys
import time
from pathlib import Path

# Not every entry ever made: a tree that changed leaves its binary behind for good, at about 13 MB each.
KEEP = 300
# Not a save for every run that only reused: each is a few hundred megabytes of the repository's cache. Past a day, the marks of what is still used are saved, so the store does not drop it as unused.
REFRESH_SECONDS = 24 * 60 * 60


def marked(store, what):
    directory = Path(store) / f".{what}"
    return sorted(p.name for p in directory.iterdir()) if directory.is_dir() else []


def pack(store, out):
    store, out = Path(store), Path(out)
    out.mkdir(parents=True, exist_ok=True)
    used, new = marked(store, "used"), marked(store, "new")
    for key in new:
        if (store / key / "contract").is_file():
            shutil.copytree(store / key, out / key, dirs_exist_ok=True)
    # Not the store's dot directories: upload-artifact leaves hidden files out.
    (out / "used.txt").write_text("".join(f"{key}\n" for key in used))
    return len(used) - len(new), len(new)


def merge(store, shards, keep=KEEP, now=None):
    store = Path(store)
    store.mkdir(parents=True, exist_ok=True)
    now = time.time() if now is None else now
    (store / ".used").mkdir(exist_ok=True)
    added = 0
    used = set()
    for shard in sorted(Path(shards).iterdir()) if Path(shards).is_dir() else []:
        listing = shard / "used.txt"
        used.update(listing.read_text().split() if listing.is_file() else [])
        for entry in sorted(p for p in shard.iterdir() if p.is_dir()):
            if not (store / entry.name / "contract").is_file() and (entry / "contract").is_file():
                shutil.copytree(entry, store / entry.name, dirs_exist_ok=True)
                # Not left as the artifact gave it: its upload drops the executable bit.
                (store / entry.name / "contract").chmod(0o755)
                added += 1
    refreshed = False
    for key in used:
        if (store / key).is_dir():
            marker = store / ".used" / key
            refreshed = refreshed or (marker.is_file() and now - marker.stat().st_mtime > REFRESH_SECONDS)
            marker.write_text("")
            os.utime(marker, (now, now))
    shutil.rmtree(store / ".new", ignore_errors=True)
    entries = [p for p in store.iterdir() if p.is_dir() and not p.name.startswith(".")]

    def last_used(entry):
        marker = store / ".used" / entry.name
        return marker.stat().st_mtime if marker.is_file() else 0

    entries.sort(key=lambda e: (-last_used(e), e.name))
    for entry in entries[keep:]:
        shutil.rmtree(entry)
        (store / ".used" / entry.name).unlink(missing_ok=True)
    kept = {e.name for e in entries[:keep]}
    for marker in (store / ".used").iterdir():
        if marker.name not in kept:
            marker.unlink()
    reused = sum(1 for key in used if key in kept) - added
    return {"reused": max(reused, 0), "added": added, "kept": len(kept), "dropped": len(entries) - len(kept), "refreshed": refreshed}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    pac = sub.add_parser("pack")
    pac.add_argument("--store", required=True)
    pac.add_argument("--out", required=True)
    mer = sub.add_parser("merge")
    mer.add_argument("--store", required=True)
    mer.add_argument("--shards", required=True)
    mer.add_argument("--keep", type=int, default=KEEP)
    args = parser.parse_args()
    if args.command == "pack":
        reused, compiled = pack(args.store, args.out)
        print(f"{reused} compiles took a kept binary, {compiled} ran")
        return 0
    result = merge(args.store, args.shards, args.keep)
    print(
        f"Spinel binaries: {result['reused']} compiles took a kept binary, {result['added']} ran and were kept; "
        f"the store holds {result['kept']} ({result['dropped']} dropped)."
    )
    if path := os.environ.get("GITHUB_OUTPUT"):
        with open(path, "a") as f:
            # Not saved again unchanged: each save is a few hundred megabytes of the repository's cache.
            f.write(f"changed={'true' if result['added'] or result['dropped'] or result['refreshed'] else 'false'}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
