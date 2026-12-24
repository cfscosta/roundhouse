#!/usr/bin/env python3
"""Which of the repository's Spinel binary stores (docs/ci/README.md, "Spinel binaries kept between runs") no run reads any more."""

import argparse
import json
import re
import subprocess
import sys
import time
from datetime import datetime

STORE = re.compile(r"^(?:added-)?spinel-objects-.*?([0-9a-f]{40})-\d+-\d+$")
# Not as soon as the pin is another revision: the roll saves its candidate's store before the pin moves to it, and a run that began on the pin before still reads that one's.
EARLIER_PIN_SECONDS = 60 * 60
# Not as soon as a newer save exists: a job that was just given the older key is still downloading it.
SUPERSEDED_SECONDS = 10 * 60


def seconds(stamp):
    return datetime.fromisoformat(stamp.replace("Z", "+00:00")).timestamp()


def plan(caches, pin, open_pulls, now):
    stores = []
    for cache in caches:
        named = STORE.match(cache["key"])
        if named:
            stores.append((cache, named.group(1), (cache["key"].rsplit("-", 2)[0], cache["ref"])))
    newest = {}
    for cache, _, family in stores:
        if family not in newest or seconds(cache["created_at"]) > seconds(newest[family]["created_at"]):
            newest[family] = cache
    out = []
    for cache, revision, family in stores:
        pull = re.match(r"refs/pull/(\d+)/merge$", cache["ref"])
        if pull and int(pull.group(1)) not in open_pulls:
            out.append((cache["id"], "its pull request is closed"))
        elif revision != pin and now - seconds(cache["created_at"]) > EARLIER_PIN_SECONDS:
            out.append((cache["id"], "it is another Spinel revision's"))
        elif newest[family] is not cache and now - seconds(newest[family]["created_at"]) > SUPERSEDED_SECONDS:
            out.append((cache["id"], "a newer save replaced it"))
    return out


def gh(*args):
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True)
    parser.add_argument("--pin", required=True)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    # Not a pin read as empty or cut short: every store would then be another revision's, and the trim would take them all.
    if not re.fullmatch(r"[0-9a-f]{40}", args.pin.strip()):
        print(f"::error::{args.pin!r} is not a Spinel revision: nothing is deleted")
        return 1
    caches = [json.loads(line) for line in gh("api", "--paginate", f"repos/{args.repo}/actions/caches?per_page=100", "--jq", ".actions_caches[] | {id, key, ref, created_at, size_in_bytes}").splitlines() if line.strip()]
    pulls = {int(n) for n in gh("pr", "list", "--repo", args.repo, "--state", "open", "--limit", "1000", "--json", "number", "--jq", ".[].number").split()}
    doomed = plan(caches, args.pin.strip(), pulls, time.time())
    by_id = {cache["id"]: cache for cache in caches}
    freed = 0
    for cache_id, reason in doomed:
        cache = by_id[cache_id]
        if args.apply:
            # Not fatal: another trim, or GitHub's own eviction, may have taken it first.
            done = subprocess.run(["gh", "api", "-X", "DELETE", f"repos/{args.repo}/actions/caches/{cache_id}"], capture_output=True, text=True)
            if done.returncode != 0:
                print(f"- not deleted: `{cache['key']}` ({done.stderr.strip()[:120]})")
                continue
        freed += cache.get("size_in_bytes") or 0
        print(f"- `{cache['key']}` on `{cache['ref']}`: {reason}")
    held = sum(c.get("size_in_bytes") or 0 for c in caches if STORE.match(c["key"]))
    print(f"\nSpinel binary stores: {len(doomed)} {'deleted' if args.apply else 'to delete'}, {freed / 2**20:.0f} MB of {held / 2**20:.0f} MB.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
