"""Offline tests for release verification records."""

import unittest

import release_record as record

REPORT = {"packages": [{"name": name, "version": "1.2.0", "status": "published-verified"} for name in record.CRATES]}


class ReleaseRecordTests(unittest.TestCase):
    def test_table_round_trips_and_is_complete(self):
        body = "Notes\n\n" + record.table(REPORT)
        self.assertEqual(record.results(body)["xgpui-luma-plot"], ("1.2.0", "published-verified"))
        self.assertTrue(record.is_complete(body))

    def test_incomplete_records(self):
        failed = {"packages": REPORT["packages"][:4] + [{**REPORT["packages"][4], "status": "verification-failed"}]}
        cases = {
            "missing crate": record.table({"packages": REPORT["packages"][:4]}),
            "failed crate": record.table(failed),
            "marked superseded": "Superseded by a repair release.\n" + record.table(REPORT),
            "no table": "Generated notes only",
        }
        for name, body in cases.items():
            with self.subTest(name):
                self.assertFalse(record.is_complete(body))

    def test_baseline_is_newest_completed_release_tag(self):
        good = record.table(REPORT)
        releases = [
            ("release-2026-12-03-aaaaaaaaaaaa", record.table({"packages": REPORT["packages"][:2]})),
            ("v1.0.2", good),
            ("release-2026-12-02-bbbbbbbbbbbb", good),
            ("release-2026-11-01-cccccccccccc", good),
        ]
        self.assertEqual(record.pick_baseline(releases), "release-2026-12-02-bbbbbbbbbbbb")
        self.assertIsNone(record.pick_baseline(releases[:2]))


if __name__ == "__main__":
    unittest.main()
