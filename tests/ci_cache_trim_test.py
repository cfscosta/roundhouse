"""Which Spinel binary stores the trim deletes, without GitHub."""

import importlib.util
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[1]
spec = importlib.util.spec_from_file_location("ci_cache_trim", ROOT / "scripts/ci-cache-trim.py")
trim = importlib.util.module_from_spec(spec)
spec.loader.exec_module(trim)

PIN, EARLIER = "a" * 40, "b" * 40
NOW = trim.seconds("2026-12-24T12:00:00Z")


def cache(cache_id, key, ref="refs/heads/main", created="2026-12-24T06:00:00Z"):
    return {"id": cache_id, "key": key, "ref": ref, "created_at": created, "size_in_bytes": 1}


class Plan(unittest.TestCase):
    def deleted(self, caches, pulls=()):
        return dict(trim.plan(caches, PIN, set(pulls), NOW))

    def test_an_earlier_pins_store_goes_once_no_run_on_it_is_left(self):
        deleted = self.deleted([
            cache(1, f"spinel-objects-toolchain-slim-{EARLIER}-100-1"),
            cache(2, f"spinel-objects-framework-{EARLIER}-100-1", created="2026-12-24T11:30:00Z"),
            cache(3, f"spinel-objects-toolchain-slim-{PIN}-200-1"),
        ])
        self.assertEqual(deleted, {1: "it is another Spinel revision's"})

    def test_the_rolls_candidate_store_is_kept_until_the_pin_can_have_moved_to_it(self):
        candidate = "c" * 40
        self.assertEqual(self.deleted([cache(1, f"spinel-objects-toolchain-slim-{candidate}-300-1", created="2026-12-24T11:40:00Z")]), {})

    def test_a_save_a_newer_one_replaced_goes_and_the_newest_stays(self):
        deleted = self.deleted([
            cache(1, f"spinel-objects-framework-{PIN}-100-1", created="2026-12-24T08:00:00Z"),
            cache(2, f"spinel-objects-framework-{PIN}-200-1", created="2026-12-24T09:00:00Z"),
            cache(3, f"spinel-objects-framework-{PIN}-200-2", created="2026-12-24T11:00:00Z"),
            cache(4, f"spinel-objects-toolchain-slim-{PIN}-200-2", created="2026-12-24T07:00:00Z"),
            cache(5, f"spinel-objects-toolchain-full-{PIN}-150-1", created="2026-12-24T07:00:00Z"),
        ])
        self.assertEqual(deleted, {1: "a newer save replaced it", 2: "a newer save replaced it"})

    def test_a_save_replaced_a_moment_ago_may_still_be_read(self):
        deleted = self.deleted([
            cache(1, f"spinel-objects-framework-{PIN}-100-1", created="2026-12-24T08:00:00Z"),
            cache(2, f"spinel-objects-framework-{PIN}-200-1", created="2026-12-24T11:55:00Z"),
        ])
        self.assertEqual(deleted, {})

    def test_what_a_pull_request_added_goes_when_it_closes_and_not_before(self):
        caches = [
            cache(1, f"added-spinel-objects-toolchain-slim-{PIN}-100-1", ref="refs/pull/7/merge"),
            cache(2, f"added-spinel-objects-toolchain-slim-{PIN}-110-1", ref="refs/pull/8/merge"),
            cache(3, f"added-spinel-objects-toolchain-slim-{PIN}-120-1", ref="refs/pull/8/merge", created="2026-12-24T09:00:00Z"),
        ]
        self.assertEqual(self.deleted(caches, pulls=[8]), {1: "its pull request is closed", 2: "a newer save replaced it"})
        self.assertEqual(self.deleted(caches, pulls=[7, 8]), {2: "a newer save replaced it"})

    def test_a_cache_that_is_not_a_store_is_never_touched(self):
        deleted = self.deleted([
            cache(1, f"spinel-sccache-Linux-X64-{EARLIER}"),
            cache(2, "v0-rust-unit-Linux-x64-7165e26c-1223cffb", ref="refs/pull/7/merge"),
            cache(3, f"campfire-oracle-{EARLIER}-ruby4.0.9-v1"),
            cache(4, "spinel-timings"),
        ])
        self.assertEqual(deleted, {})


class Pin(unittest.TestCase):
    def test_a_pin_that_is_not_a_revision_deletes_nothing(self):
        for pin in ("", "850ed611bab4", "not a revision"):
            done = subprocess.run(
                ["python3", "-B", str(ROOT / "scripts/ci-cache-trim.py"), "--repo", "nobody/nothing", "--pin", pin, "--apply"],
                # Not the real client: reaching it at all would be the failure.
                env={"PATH": "/usr/bin:/bin"},
                capture_output=True,
                text=True,
            )
            self.assertEqual(done.returncode, 1, done.stderr)
            self.assertIn("nothing is deleted", done.stdout)


if __name__ == "__main__":
    unittest.main()
