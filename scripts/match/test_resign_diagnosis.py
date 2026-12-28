import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from resign_diagnosis import is_current, iter_games


JCSA = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard"


class ManifestTests(unittest.TestCase):
    def test_iterator_extracts_games_only_from_version_nine(self):
        with tempfile.TemporaryDirectory() as root:
            for version in (8, 9):
                run = Path(root) / f"run-{version}"
                pairs = run / "pairs"
                pairs.mkdir(parents=True)
                (run / "manifest.json").write_text(json.dumps({"format_version": version}), encoding="utf-8")
                (pairs / "0.json").write_text(json.dumps({"pair_number": 0, "games": [{}]}), encoding="utf-8")
            self.assertEqual(list(iter_games(root)), [("run-9", {"format_version": 9}, 0, 0, {})])

    def test_current_configuration_requires_canonical_jcsa_rules(self):
        engine = {"identity": {"kind": "commit", "hash": "a" * 40}, "limit": {"kind": "time"}}
        manifest = {"format_version": 9, "candidate": engine, "baseline": engine}
        boundary = "2026-12-01"
        with patch("resign_diagnosis.commit_date", return_value=boundary):
            self.assertTrue(is_current(dict(manifest, canonical_rules=JCSA), boundary))
            for value in ("JCSA", JCSA.split("+"), "+".join(reversed(JCSA.split("+")))):
                with self.subTest(value=value):
                    self.assertFalse(is_current(dict(manifest, canonical_rules=value), boundary))


if __name__ == "__main__":
    unittest.main()
