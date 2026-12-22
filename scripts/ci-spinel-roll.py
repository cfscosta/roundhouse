#!/usr/bin/env python3
"""Whether a candidate Spinel may replace the pinned one (.github/spinel-revision)."""

import argparse
import json
import os
import sys
from pathlib import Path

# Not every failure: six compiles of about eight minutes on four slots is what fits a revision's share of the shard's limit.
MAX_SUSPECTS = 6
REVISIONS = ("candidate", "baseline")
HEADINGS = {
    "regressions": "Fail on the candidate, pass on the pinned revision",
    "undetermined": "Not decided",
    "shared": "Fail on both revisions",
    "recovered": "Passed when run again on the candidate",
}


def read_records(path, kind):
    path = Path(path)
    if not path.is_file():
        return []
    records = []
    for line in path.read_text().splitlines():
        try:
            record = json.loads(line)
        except ValueError:
            continue
        if isinstance(record, dict) and record.get("kind") == kind and isinstance(record.get("name"), str):
            records.append(record)
    return records


def outcomes(records):
    seen = {}
    for record in records:
        name = record["name"]
        # Not the last record: a test that failed beside a shared build and passed alone has both, and it passed.
        if record.get("ok") is True:
            seen[name] = "pass"
        elif seen.get(name) != "pass":
            seen[name] = "timeout" if record.get("timed_out") is True or seen.get(name) == "timeout" else "fail"
    return seen


def suspects(planned, records, limit=MAX_SUSPECTS):
    seen = outcomes(records)
    # Not in the plan's order: a test with an answer is worth a slot before one the deadline kept from starting.
    order = {"fail": 0, "timeout": 1, None: 2}
    failing = sorted((t for t in planned if seen.get(t) != "pass"), key=lambda t: order[seen.get(t)])
    return failing[:limit], failing[limit:]


def shard_verdict(directory, kind, shard):
    found = {key: [] for key in HEADINGS}
    label = f"{kind} shard {shard}"
    summary_path = Path(directory) / f"{kind}-{shard}.json"
    if not summary_path.is_file():
        found["undetermined"].append(f"{label}: no result (the shard did not reach its second run)")
        return found
    summary = json.loads(summary_path.read_text())
    candidate, baseline = (
        outcomes(read_records(Path(directory) / f"{kind}-{shard}-{revision}.jsonl", kind)) for revision in REVISIONS
    )
    for name in summary["suspects"]:
        on_candidate, on_baseline = candidate.get(name), baseline.get(name)
        if on_candidate == "pass":
            found["recovered"].append(f"`{name}` ({label})")
        elif on_candidate is None or on_baseline is None:
            missing = "candidate" if on_candidate is None else "pinned revision"
            found["undetermined"].append(f"`{name}` ({label}): not run on the {missing}")
        elif on_baseline == "pass":
            how = "stopped at the limit" if on_candidate == "timeout" else "failed"
            found["regressions"].append(f"`{name}` ({label}): {how}")
        else:
            found["shared"].append(f"`{name}` ({label})")
    for name in summary["unchecked"]:
        found["undetermined"].append(f"`{name}` ({label}): not run again, more than {MAX_SUSPECTS} failed in this shard")
    return found


def verdict(directory, shards, lanes, candidate, baseline):
    found = {key: [] for key in HEADINGS}
    for lane, result in lanes:
        if result != "success":
            # Not a regression: these lanes have no run on the pinned revision to be compared with.
            found["undetermined"].append(f"{lane}: {result or 'no result'}")
    for kind, shard in shards:
        for key, items in shard_verdict(directory, kind, shard).items():
            found[key].extend(items)
    advance = not found["regressions"] and not found["undetermined"]
    lines = [
        f"## Spinel roll: {'advance' if advance else 'blocked'}",
        "",
        f"Candidate `{candidate}`, pinned `{baseline}` "
        f"([changes](https://github.com/matz/spinel/compare/{baseline}...{candidate})).",
    ]
    for key, heading in HEADINGS.items():
        if found[key]:
            lines += ["", f"### {heading}", "", *(f"- {item}" for item in found[key])]
    return {"advance": advance, "candidate": candidate, "baseline": baseline, **found}, "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    sus = sub.add_parser("suspects")
    sus.add_argument("--kind", required=True)
    sus.add_argument("--shard", required=True)
    sus.add_argument("--records", required=True)
    sus.add_argument("--out", required=True)
    ver = sub.add_parser("verdict")
    ver.add_argument("--dir", required=True)
    ver.add_argument("--toolchain-shards", type=int, required=True)
    ver.add_argument("--framework-shards", required=True)
    ver.add_argument("--lane", action="append", default=[])
    ver.add_argument("--candidate", required=True)
    ver.add_argument("--baseline", required=True)
    ver.add_argument("--out", required=True)
    args = parser.parse_args()
    if args.command == "suspects":
        planned = [line.strip() for line in sys.stdin if line.strip()]
        chosen, unchecked = suspects(planned, read_records(args.records, args.kind))
        out = Path(args.out)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps({"kind": args.kind, "shard": args.shard, "planned": planned, "suspects": chosen, "unchecked": unchecked}))
        # Not an empty line for none: the caller would read it as one suspect with no name.
        if chosen:
            print("\n".join(chosen))
        return 0
    shards = [("toolchain", i) for i in range(args.toolchain_shards)]
    shards += [("framework", shard["shard"]) for shard in json.loads(args.framework_shards)]
    lanes = [tuple(lane.split("=", 1)) for lane in args.lane]
    result, report = verdict(args.dir, shards, lanes, args.candidate, args.baseline)
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "verdict.json").write_text(json.dumps(result))
    (out / "report.md").write_text(report)
    print(report)
    if path := os.environ.get("GITHUB_OUTPUT"):
        with open(path, "a") as f:
            f.write(f"advance={'true' if result['advance'] else 'false'}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
