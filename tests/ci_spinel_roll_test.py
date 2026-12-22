"""The Spinel roll's suspects, verdict and second run, without GitHub or a compiler."""

import importlib.util
import json
import os
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[1]
spec = importlib.util.spec_from_file_location("ci_spinel_roll", ROOT / "scripts/ci-spinel-roll.py")
roll = importlib.util.module_from_spec(spec)
spec.loader.exec_module(roll)


def record(name, ok, kind="toolchain", **more):
    return {"kind": kind, "name": name, "seconds": 1, "ok": ok, **more}


def write_records(path, records):
    Path(path).write_text("".join(json.dumps(r) + "\n" for r in records))


def executable(path, text):
    path = Path(path)
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    return path


class Suspects(unittest.TestCase):
    def test_a_test_that_passed_alone_after_failing_beside_a_shared_build_is_not_a_suspect(self):
        records = [record("a", False), record("a", True), record("b", True), record("c", False)]
        self.assertEqual(roll.suspects(["a", "b", "c"], records), (["c"], []))

    def test_a_planned_test_without_a_record_is_a_suspect_after_those_with_an_answer(self):
        records = [record("stopped", False, timed_out=True), record("failed", False)]
        chosen, unchecked = roll.suspects(["unstarted", "stopped", "failed"], records)
        self.assertEqual(chosen, ["failed", "stopped", "unstarted"])
        self.assertEqual(unchecked, [])

    def test_failures_past_the_limit_are_named_as_unchecked(self):
        planned = [f"t{i}" for i in range(roll.MAX_SUSPECTS + 2)]
        chosen, unchecked = roll.suspects(planned, [])
        self.assertEqual(chosen, planned[: roll.MAX_SUSPECTS])
        self.assertEqual(unchecked, planned[roll.MAX_SUSPECTS :])

    def test_another_kinds_record_does_not_answer_for_a_test(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "records.jsonl"
            write_records(path, [record("a", True, kind="framework")])
            self.assertEqual(roll.read_records(path, "toolchain"), [])


class Verdict(unittest.TestCase):
    def shard(self, directory, kind, shard, suspects, candidate, baseline, unchecked=()):
        directory = Path(directory)
        (directory / f"{kind}-{shard}.json").write_text(
            json.dumps({"kind": kind, "shard": shard, "planned": [], "suspects": suspects, "unchecked": list(unchecked)})
        )
        write_records(directory / f"{kind}-{shard}-candidate.jsonl", candidate)
        write_records(directory / f"{kind}-{shard}-baseline.jsonl", baseline)

    def verdict(self, directory, shards=(("toolchain", 0),), lanes=(("spinel-build", "success"),)):
        return roll.verdict(directory, list(shards), list(lanes), "c" * 40, "b" * 40)

    def test_a_shard_with_no_failures_lets_the_pin_move(self):
        with tempfile.TemporaryDirectory() as directory:
            self.shard(directory, "toolchain", 0, [], [], [])
            result, report = self.verdict(directory)
            self.assertTrue(result["advance"])
            self.assertIn("Spinel roll: advance", report)
            self.assertIn(f"compare/{'b' * 40}...{'c' * 40}", report)

    def test_a_failure_the_pinned_revision_passes_holds_the_pin(self):
        with tempfile.TemporaryDirectory() as directory:
            self.shard(
                directory,
                "toolchain",
                0,
                ["broke", "slow"],
                [record("broke", False), record("slow", False, timed_out=True)],
                [record("broke", True), record("slow", True)],
            )
            result, report = self.verdict(directory)
            self.assertFalse(result["advance"])
            self.assertEqual(
                result["regressions"],
                ["`broke` (toolchain shard 0): failed", "`slow` (toolchain shard 0): stopped at the limit"],
            )
            self.assertIn("Fail on the candidate, pass on the pinned revision", report)

    def test_a_failure_on_both_revisions_or_a_pass_on_the_second_run_does_not_hold_it(self):
        with tempfile.TemporaryDirectory() as directory:
            self.shard(
                directory,
                "framework",
                2,
                ["ours", "flaky", "both_slow"],
                [record("ours", False, "framework"), record("flaky", True, "framework"), record("both_slow", False, "framework", timed_out=True)],
                [record("ours", False, "framework"), record("flaky", True, "framework"), record("both_slow", False, "framework", timed_out=True)],
            )
            result, _ = self.verdict(directory, shards=[("framework", 2)])
            self.assertTrue(result["advance"])
            self.assertEqual(result["shared"], ["`ours` (framework shard 2)", "`both_slow` (framework shard 2)"])
            self.assertEqual(result["recovered"], ["`flaky` (framework shard 2)"])

    def test_what_was_not_run_on_both_revisions_holds_the_pin_as_undecided(self):
        with tempfile.TemporaryDirectory() as directory:
            self.shard(directory, "toolchain", 0, ["no_baseline"], [record("no_baseline", False)], [], unchecked=["seventh"])
            result, _ = self.verdict(directory, shards=[("toolchain", 0), ("toolchain", 1)])
            self.assertFalse(result["advance"])
            self.assertEqual(result["regressions"], [])
            self.assertEqual(len(result["undetermined"]), 3)
            self.assertIn("not run on the pinned revision", result["undetermined"][0])
            self.assertIn("more than", result["undetermined"][1])
            self.assertIn("toolchain shard 1: no result", result["undetermined"][2])

    def test_a_lane_without_a_second_run_holds_the_pin_when_it_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            self.shard(directory, "toolchain", 0, [], [], [])
            result, _ = self.verdict(directory, lanes=[("spinel-build", "success"), ("spinel-compare", "failure"), ("spinel-build (pinned compiler)", "")])
            self.assertFalse(result["advance"])
            self.assertEqual(result["undetermined"], ["spinel-compare: failure", "spinel-build (pinned compiler): no result"])

    def test_the_command_writes_the_verdict_the_report_and_the_output(self):
        with tempfile.TemporaryDirectory() as directory:
            directory = Path(directory)
            records = directory / "records"
            records.mkdir()
            for shard in range(2):
                self.shard(records, "toolchain", shard, [], [], [])
            self.shard(records, "framework", 0, [], [], [])
            output = directory / "output"
            subprocess.run(
                [
                    "python3", "-B", roll.__file__, "verdict", "--dir", str(records), "--toolchain-shards", "2",
                    "--framework-shards", json.dumps([{"shard": 0, "tests": ["x"]}]), "--lane", "spinel-build=success",
                    "--candidate", "c" * 40, "--baseline", "b" * 40, "--out", str(directory / "out"),
                ],
                env={**os.environ, "GITHUB_OUTPUT": str(output)},
                check=True,
                capture_output=True,
            )
            self.assertEqual(output.read_text(), "advance=true\n")
            self.assertTrue(json.loads((directory / "out/verdict.json").read_text())["advance"])
            self.assertIn("Spinel roll: advance", (directory / "out/report.md").read_text())


class SecondRun(unittest.TestCase):
    """ci-spinel-roll-recheck.sh on a toolchain shard, with a compiler that only names its revision."""

    FAILS = {"candidate": {"regressed", "shared", "tiny_api"}, "baseline": {"shared"}}

    def dist(self, path, revision, staged):
        path.mkdir(parents=True)
        real = "spinel-real" if staged else "spinel"
        executable(path / real, f"#!/bin/sh\necho {revision}\n")
        if staged:
            shutil.copy(ROOT / "scripts/spinel-slots", path / "spinel")
        for name in ["spin", "spinel_rbs_extract", "spinel-cext-build"]:
            (path / name).write_text("")
        (path / "revision.txt").write_text(revision + "\n")
        return path

    def test_each_suspect_is_judged_by_the_compiler_of_its_revision(self):
        with tempfile.TemporaryDirectory() as directory:
            tmp = Path(directory).resolve()
            candidate = self.dist(tmp / "spinel-dist", "candidate", staged=True)
            baseline = self.dist(tmp / "spinel-dist-baseline", "baseline", staged=False)
            bins = tmp / "bin"
            bins.mkdir()
            # Not the system's: macOS has no flock, and the slots wrapper only needs it to succeed here.
            executable(bins / "flock", "#!/bin/sh\nexit 0\n")
            shim = tmp / "spinel-shim"
            shim.mkdir()
            executable(shim / "spinel", f'#!/bin/sh\nexec "{candidate}/spinel" -O0 "$@"\n')
            fails = " ".join(f"{revision}:{name}" for revision, names in self.FAILS.items() for name in names)
            suite = executable(
                tmp / "suite",
                "#!/bin/sh\n"
                'for name; do :; done\n'
                '[ "$TINY" = 1 ] && name=tiny_api\n'
                'revision=$(spinel --version) || exit 3\n'
                f'for fail in {fails}; do [ "$fail" = "$revision:$name" ] && exit 1; done\n'
                "exit 0\n",
            )
            tiny = executable(tmp / "tiny", f'#!/bin/sh\nTINY=1 exec "{suite}" "$@"\n')
            records = tmp / "toolchain-4.jsonl"
            write_records(records, [record("passing", True), record("regressed", False), record("shared", False), record("flaky", False), record("tiny_api", False)])
            out = tmp / "spinel-roll"
            result = subprocess.run(
                ["bash", "scripts/ci-spinel-roll-recheck.sh", "toolchain", "4", str(records)],
                cwd=ROOT,
                input="passing\nregressed\nshared\nflaky\nunstarted\ntiny_api\n",
                text=True,
                capture_output=True,
                env={
                    **{k: v for k, v in os.environ.items() if not k.startswith(("CI_SPINEL_", "RH_SPINEL_", "GITHUB_"))},
                    "PATH": f"{shim}:{candidate}:{bins}:{os.environ['PATH']}",
                    "RUNNER_TEMP": str(tmp),
                    "SPINEL_SLOTS_REAL": str(candidate / "spinel-real"),
                    "SPINEL_SLOTS_DIR": str(tmp / "slots"),
                    "SPINEL_TOOLCHAIN_BIN": str(suite),
                    "TINY_API_BIN": str(tiny),
                    "CI_SPINEL_ROLL_OUT": str(out),
                    "CI_SPINEL_ROLL_CANDIDATE": str(candidate),
                    "CI_SPINEL_ROLL_BASELINE": str(baseline),
                    "CI_SPINEL_ROLL_LIMIT": "60",
                },
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            summary = json.loads((out / "toolchain-4.json").read_text())
            self.assertEqual(summary["suspects"], ["regressed", "shared", "flaky", "tiny_api", "unstarted"])
            verdict, _ = roll.verdict(out, [("toolchain", 4)], [], "c" * 40, "b" * 40)
            self.assertEqual(
                verdict["regressions"],
                ["`regressed` (toolchain shard 4): failed", "`tiny_api` (toolchain shard 4): failed"],
            )
            self.assertEqual(verdict["shared"], ["`shared` (toolchain shard 4)"])
            self.assertEqual(verdict["recovered"], ["`flaky` (toolchain shard 4)", "`unstarted` (toolchain shard 4)"])
            self.assertEqual(verdict["undetermined"], [])

    def test_a_shard_that_passed_runs_nothing_again_and_still_reports(self):
        with tempfile.TemporaryDirectory() as directory:
            tmp = Path(directory).resolve()
            records = tmp / "toolchain-0.jsonl"
            write_records(records, [record("passing", True)])
            out = tmp / "spinel-roll"
            result = subprocess.run(
                ["bash", "scripts/ci-spinel-roll-recheck.sh", "toolchain", "0", str(records)],
                cwd=ROOT,
                input="passing\n",
                text=True,
                capture_output=True,
                env={
                    **os.environ,
                    "RUNNER_TEMP": str(tmp),
                    "CI_SPINEL_ROLL_OUT": str(out),
                    "CI_SPINEL_ROLL_CANDIDATE": str(tmp / "absent"),
                    "CI_SPINEL_ROLL_BASELINE": str(tmp / "absent-too"),
                },
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            verdict, _ = roll.verdict(out, [("toolchain", 0)], [], "c" * 40, "b" * 40)
            self.assertTrue(verdict["advance"])


if __name__ == "__main__":
    unittest.main()
