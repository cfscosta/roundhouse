"""Combine three independent runs of each SQLite benchmark."""
import json
import statistics
import subprocess
from collections import defaultdict

labels = ["hit", "miss", "10 rows", "100 rows", "rotating IDs"]
for controls in [False, True]:
    args = ["cargo", "run", "--release", "--locked", "--quiet"]
    if controls:
        args += ["--example", "controls"]
    samples = defaultdict(list)
    for _ in range(3):
        lines = subprocess.check_output(args, text=True).splitlines()
        assert len(lines) == (20 if controls else 4)
        for i, line in enumerate(lines):
            row = json.loads(line)
            samples[row["engine"], row.get("case", i)].extend(row["us"])
    print("Controls" if controls else "Pilot")
    for (name, case), times in sorted(samples.items()):
        assert len(times) == 21
        print(f"{name:20} {labels[case]:14} {statistics.median(times):7.2f} us")
