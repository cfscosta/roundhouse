"""The Spinel binaries kept between runs: what a shard sets aside, and what the store keeps."""

import importlib.util
import os
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[1]
spec = importlib.util.spec_from_file_location("ci_spinel_objects", ROOT / "scripts/ci-spinel-objects.py")
objects = importlib.util.module_from_spec(spec)
spec.loader.exec_module(objects)


def entry(store, key, used=None, new=False):
    store = Path(store)
    (store / key).mkdir(parents=True)
    (store / key / "contract").write_text(key)
    (store / key / "compile.stdout").write_text("")
    (store / key / "compile.stderr").write_text("")
    if used is not None:
        (store / ".used").mkdir(exist_ok=True)
        (store / ".used" / key).write_text("")
        os.utime(store / ".used" / key, (used, used))
    if new:
        (store / ".new").mkdir(exist_ok=True)
        (store / ".new" / key).write_text("")


def names(directory):
    return sorted(p.name for p in Path(directory).iterdir() if p.is_dir() and not p.name.startswith("."))


class Pack(unittest.TestCase):
    def test_a_shard_sets_aside_what_it_compiled_and_lists_what_it_used(self):
        with tempfile.TemporaryDirectory() as directory:
            store, out = Path(directory) / "store", Path(directory) / "out"
            entry(store, "restored", used=1)
            entry(store, "compiled", used=2, new=True)
            entry(store, "idle")
            self.assertEqual(objects.pack(store, out), (1, 1))
            self.assertEqual(names(out), ["compiled"])
            self.assertEqual((out / "used.txt").read_text().split(), ["compiled", "restored"])
            self.assertEqual([p.name for p in out.iterdir() if p.name.startswith(".")], [], "upload-artifact leaves hidden files out")

    def test_a_shard_without_a_store_sets_aside_nothing(self):
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory) / "out"
            self.assertEqual(objects.pack(Path(directory) / "absent", out), (0, 0))
            self.assertEqual((out / "used.txt").read_text(), "")


class Merge(unittest.TestCase):
    def shard(self, shards, name, used, new=()):
        directory = Path(shards) / name
        directory.mkdir(parents=True)
        for key in new:
            entry(directory, key)
        (directory / "used.txt").write_text("".join(f"{key}\n" for key in used))

    def test_the_store_takes_what_the_shards_compiled(self):
        with tempfile.TemporaryDirectory() as directory:
            store, shards = Path(directory) / "store", Path(directory) / "shards"
            entry(store, "old", used=100)
            self.shard(shards, "spinel-objects-toolchain-0", ["old", "a"], new=["a"])
            self.shard(shards, "spinel-objects-toolchain-1", ["b"], new=["b"])
            result = objects.merge(store, shards, now=200)
            self.assertEqual(result, {"reused": 1, "added": 2, "kept": 3, "dropped": 0, "refreshed": False})
            self.assertEqual(names(store), ["a", "b", "old"])
            self.assertEqual((store / "a" / "contract").read_text(), "a")
            self.assertTrue(os.access(store / "a" / "contract", os.X_OK), "an artifact's upload drops the executable bit")
            self.assertEqual((store / ".used" / "old").stat().st_mtime, 200)
            self.assertFalse((store / ".new").exists())

    def test_past_its_size_the_store_drops_what_was_used_longest_ago(self):
        with tempfile.TemporaryDirectory() as directory:
            store, shards = Path(directory) / "store", Path(directory) / "shards"
            entry(store, "last-week", used=100)
            entry(store, "yesterday", used=500)
            entry(store, "never-marked")
            self.shard(shards, "spinel-objects-toolchain-0", ["today"], new=["today"])
            result = objects.merge(store, shards, keep=2, now=900)
            self.assertEqual(names(store), ["today", "yesterday"])
            self.assertEqual(result["dropped"], 2)
            self.assertEqual(sorted(p.name for p in (store / ".used").iterdir()), ["today", "yesterday"])

    def test_a_run_that_compiled_nothing_and_dropped_nothing_leaves_the_store_unsaved(self):
        with tempfile.TemporaryDirectory() as directory:
            store, shards = Path(directory) / "store", Path(directory) / "shards"
            entry(store, "old", used=time.time() - 60)
            self.shard(shards, "spinel-objects-toolchain-0", ["old"])
            output = Path(directory) / "output"
            subprocess.run(
                ["python3", "-B", objects.__file__, "merge", "--store", str(store), "--shards", str(shards)],
                env={**os.environ, "GITHUB_OUTPUT": str(output)},
                check=True,
                capture_output=True,
            )
            self.assertEqual(output.read_text(), "changed=false\n")
            self.shard(shards, "spinel-objects-toolchain-1", ["fresh"], new=["fresh"])
            output.write_text("")
            subprocess.run(
                ["python3", "-B", objects.__file__, "merge", "--store", str(store), "--shards", str(shards)],
                env={**os.environ, "GITHUB_OUTPUT": str(output)},
                check=True,
                capture_output=True,
            )
            self.assertEqual(output.read_text(), "changed=true\n")

    def test_a_run_that_only_reused_saves_its_marks_once_they_are_a_day_old(self):
        with tempfile.TemporaryDirectory() as directory:
            store, shards = Path(directory) / "store", Path(directory) / "shards"
            entry(store, "old", used=1000)
            self.shard(shards, "spinel-objects-toolchain-0", ["old"])
            self.assertFalse(objects.merge(store, shards, now=1000 + objects.REFRESH_SECONDS - 1)["refreshed"])
            os.utime(store / ".used" / "old", (1000, 1000))
            self.assertTrue(objects.merge(store, shards, now=1000 + objects.REFRESH_SECONDS + 1)["refreshed"])

    def test_without_shards_or_a_restored_store_there_is_nothing_to_keep(self):
        with tempfile.TemporaryDirectory() as directory:
            result = objects.merge(Path(directory) / "store", Path(directory) / "absent")
            self.assertEqual(result, {"reused": 0, "added": 0, "kept": 0, "dropped": 0, "refreshed": False})


if __name__ == "__main__":
    unittest.main()
