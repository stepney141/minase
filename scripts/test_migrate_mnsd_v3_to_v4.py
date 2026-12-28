from contextlib import redirect_stderr
import hashlib
import io
import json
import os
from pathlib import Path
import struct
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import migrate_mnsd_v3_to_v4 as migration


def old_file(rules=b"lishogi") -> bytes:
    return (b"MNSD\x03\0\0\0" + rules.ljust(32, b"\0") + b"aA01" * 10
            + bytes(32) + struct.pack("<B7xQQQQ", 2, 0, 41, 2, 8) + b"game records\0\xff")


def inspect_lishogi(_: Path) -> str:
    return "rule_set: lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only\ngames: 2\nentries: 8\n"


class RuleEncodingTests(unittest.TestCase):
    def test_all_modifiers_follow_their_groups_in_canonical_order(self):
        source = b"E1,E3,R3,P6,P5,P4,P3,P2,L3,L2,L1"
        rules, codes = migration.encode_rules(source.ljust(32, b"\0"))
        self.assertEqual(rules, bytes((3, 3, 3, 3, 0x7F)) + bytes(27))
        self.assertEqual(
            migration.expected_rule_set(codes),
            "lion-counter:unconditional-non-lion+kirin-promotion-recapture+per-step-protection"
            "+promotion:zone-with-entry-delay+lance-last-rank-rescue+go-between-last-rank-rescue"
            "+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-fourth"
            "+exhaustion:immediate-bare-king+royal-capture-only",
        )

    def test_legacy_codes_encode_and_display_in_canonical_order(self):
        for source, prefix, canonical in (
            ("r1,E0,p0,l0", (1, 1, 1, 1, 0), "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard"),
            ("L4,P0,E0,L0,R1", (2, 1, 1, 1, 0), "lion-counter:protected-non-lion+promotion:standard+repetition:fourfold-draw+exhaustion:standard"),
            ("P0,E0,L1,R1", (3, 1, 1, 1, 0), "lion-counter:unconditional-non-lion+promotion:standard+repetition:fourfold-draw+exhaustion:standard"),
            ("P1,E0,R1,L0", (1, 2, 1, 1, 0), "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:standard"),
            ("P2,E0,R1,L0", (1, 3, 1, 1, 0), "lion-counter:protected+promotion:zone-with-entry-delay+repetition:fourfold-draw+exhaustion:standard"),
            ("R2,E0,P0,L0", (1, 1, 2, 1, 0), "lion-counter:protected+promotion:standard+repetition:forbid-any+exhaustion:standard"),
            ("R3,E0,P0,L0", (1, 1, 3, 1, 0), "lion-counter:protected+promotion:standard+repetition:forbid-fourth+exhaustion:standard"),
            ("E2,R1,P0,L0", (1, 1, 1, 2, 0), "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none"),
            ("E3,R1,P0,L0", (1, 1, 1, 3, 0), "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:immediate-bare-king"),
            ("L2,E0,R1,P0,L0", (1, 1, 1, 1, 0x01), "lion-counter:protected+kirin-promotion-recapture+promotion:standard+repetition:fourfold-draw+exhaustion:standard"),
            ("L3,E0,R1,P0,L0", (1, 1, 1, 1, 0x02), "lion-counter:protected+per-step-protection+promotion:standard+repetition:fourfold-draw+exhaustion:standard"),
            ("P3,E0,R1,P0,L0", (1, 1, 1, 1, 0x04), "lion-counter:protected+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:standard"),
            ("P4,E0,R1,P0,L0", (1, 1, 1, 1, 0x08), "lion-counter:protected+promotion:standard+go-between-last-rank-rescue+repetition:fourfold-draw+exhaustion:standard"),
            ("P5,E0,R1,P0,L0", (1, 1, 1, 1, 0x10), "lion-counter:protected+promotion:standard+deferred-pawn-last-rank-only+repetition:fourfold-draw+exhaustion:standard"),
            ("P6,E0,R1,P0,L0", (1, 1, 1, 1, 0x20), "lion-counter:protected+promotion:standard+forced-last-rank-promotion+repetition:fourfold-draw+exhaustion:standard"),
            ("E1,E0,R1,P0,L0", (1, 1, 1, 1, 0x40), "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard+royal-capture-only"),
            ("JCSA", (1, 1, 1, 1, 0), "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard"),
            ("lishogi", (3, 1, 1, 3, 0x45), "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only"),
        ):
            with self.subTest(source=source):
                rules, codes = migration.encode_rules(source.encode().ljust(32, b"\0"))
                self.assertEqual(rules, bytes(prefix) + bytes(27))
                self.assertEqual(migration.expected_rule_set(codes), canonical)


class MigrationTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.output = self.root / "v4"
        self.output.mkdir()
        self.ledger = self.output / "ledger.jsonl"
        self.original = self.root / "first.mnsd"
        self.original.write_bytes(old_file())

    def migrate(self, *inputs, inspect=inspect_lishogi):
        migration.migrate(list(inputs), self.output, self.ledger, inspect)

    def test_preserves_tail_and_records_each_files_rules_and_hashes(self):
        custom = self.root / "second.mnsd"
        custom.write_bytes(old_file(b"e1,L4,r3,p2,L0,P6,E2"))
        expected = [
            (self.original, bytes((3, 1, 1, 3, 0x45)), "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only"),
            (custom, bytes((2, 3, 3, 2, 0x60)), "lion-counter:protected-non-lion+promotion:zone-with-entry-delay+forced-last-rank-promotion+repetition:forbid-fourth+exhaustion:none+royal-capture-only"),
        ]

        def inspect(path):
            data = path.read_bytes()
            self.assertEqual(path.parent, self.output)
            if data[8] == 3:
                return inspect_lishogi(path)
            self.assertEqual(data[8], 2)
            return "rule_set: lion-counter:protected-non-lion+promotion:zone-with-entry-delay+forced-last-rank-promotion+repetition:forbid-fourth+exhaustion:none+royal-capture-only\ngames: 2\nentries: 8\n"

        self.migrate(self.original, custom, inspect=inspect)
        ledger = []
        for source, prefix, rules in expected:
            old = source.read_bytes()
            destination = self.output / source.name
            actual = destination.read_bytes()
            self.assertEqual(actual, b"MNSD\x04\0\0\0" + prefix + bytes(27) + old[40:])
            ledger.append({"input_path": str(source), "input_sha256": hashlib.sha256(old).hexdigest(),
                           "output_path": str(destination), "output_sha256": hashlib.sha256(actual).hexdigest(),
                           "rule_set": rules, "game_count": 2, "entry_count": 8})
        self.assertEqual(self.original.read_bytes(), old_file())
        self.assertEqual(custom.read_bytes(), old_file(b"e1,L4,r3,p2,L0,P6,E2"))
        self.assertEqual([json.loads(line) for line in self.ledger.read_text().splitlines()], ledger)

    def test_any_invalid_header_prevents_all_writes(self):
        broken = self.root / "broken.mnsd"
        valid = old_file()
        cases = [
            ("truncated", valid[:151]),
            ("magic", b"X" + valid[1:]),
            ("version", valid[:4] + b"\x04" + valid[5:]),
            ("NUL padding", old_file(b"JCSA\0x")),
            ("non-ASCII rule", old_file(b"\xff")),
            ("unknown rule", old_file(b"R0")),
            ("missing group", old_file(b"L0,P0,R1")),
            ("duplicate rule", old_file(b"L0,P0,R1,E0,l0")),
            ("conflicting group", old_file(b"L1,L0,P0,R1,E0")),
            ("L4 with L1", old_file(b"L1,L4,P0,R1,E0")),
            ("commit", valid[:79] + b"z" + valid[80:]),
            ("teacher kind", valid[:112] + b"\x03" + valid[113:]),
            ("reserved", valid[:119] + b"\x01" + valid[120:]),
            ("checksum", valid[:80] + b"\x01" + valid[81:]),
            ("budget", valid[:127] + b"\x01" + valid[128:]),
        ]
        for name, data in cases:
            with self.subTest(name=name):
                broken.write_bytes(data)
                with self.assertRaisesRegex(ValueError, "broken.mnsd"):
                    self.migrate(self.original, broken)
                self.assertEqual(list(self.output.iterdir()), [])

    def test_free_space_must_exceed_total_size(self):
        second = self.root / "second.mnsd"
        second.write_bytes(old_file())
        total = 2 * len(old_file())
        with patch.object(migration.shutil, "disk_usage", return_value=SimpleNamespace(free=total)):
            with self.assertRaisesRegex(ValueError, "insufficient free space"):
                self.migrate(self.original, second)
        self.assertEqual(list(self.output.iterdir()), [])

    def test_duplicate_destination_rejected_before_writing(self):
        other = self.root / "other"
        other.mkdir()
        duplicate = other / self.original.name
        duplicate.write_bytes(old_file())
        with self.assertRaisesRegex(ValueError, "duplicate destination"):
            self.migrate(self.original, duplicate)
        self.assertEqual(list(self.output.iterdir()), [])

    def test_input_cannot_be_its_own_destination(self):
        with self.assertRaisesRegex(ValueError, "input/output alias"):
            migration.migrate([self.original], self.root, self.ledger, inspect_lishogi)
        self.assertFalse(self.ledger.exists())
        self.assertEqual(self.original.read_bytes(), old_file())

    def test_existing_output_is_not_overwritten(self):
        destination = self.output / self.original.name
        destination.write_bytes(b"existing")
        with self.assertRaisesRegex(ValueError, "destination already exists"):
            self.migrate(self.original)
        self.assertEqual(destination.read_bytes(), b"existing")
        self.assertFalse(self.ledger.exists())

    def test_hard_link_to_input_at_destination_is_rejected(self):
        destination = self.output / self.original.name
        os.link(self.original, destination)
        with self.assertRaisesRegex(ValueError, "input/output alias"):
            self.migrate(self.original)
        self.assertFalse(self.ledger.exists())
        self.assertEqual(self.original.read_bytes(), old_file())
        self.assertEqual(destination.stat().st_ino, self.original.stat().st_ino)

    def test_output_created_during_inspect_is_not_overwritten(self):
        destination = self.output / self.original.name

        def inspect(path):
            destination.write_bytes(b"concurrent output")
            return inspect_lishogi(path)

        with self.assertRaises(ValueError):
            self.migrate(self.original, inspect=inspect)
        self.assertEqual(destination.read_bytes(), b"concurrent output")
        self.assertFalse(self.ledger.exists())
        self.assertEqual(set(self.output.iterdir()), {destination})

    def test_existing_ledger_is_not_overwritten(self):
        self.ledger.write_bytes(b"existing")
        with self.assertRaises(FileExistsError):
            self.migrate(self.original)
        self.assertEqual(self.ledger.read_bytes(), b"existing")
        self.assertEqual(list(self.output.iterdir()), [self.ledger])

    def test_ledger_path_cannot_also_be_an_output(self):
        ledger = self.output / self.original.name
        with self.assertRaisesRegex(ValueError, "duplicate destination"):
            migration.migrate([self.original], self.output, ledger, inspect_lishogi)
        self.assertEqual(list(self.output.iterdir()), [])

    def test_cyclic_destination_link_is_not_overwritten(self):
        destination = self.output / self.original.name
        destination.symlink_to(destination.name)
        with self.assertRaisesRegex(ValueError, "destination already exists"):
            self.migrate(self.original)
        self.assertFalse(self.ledger.exists())
        self.assertEqual(destination.readlink(), Path(destination.name))

    def test_tail_hash_mismatch_prevents_confirmation(self):
        digest_tail = migration.digest_tail

        def hash_corrupted_tail(stream, prefix):
            with open(stream.name, "r+b") as output:
                output.seek(40)
                output.write(b"z")
            with open(stream.name, "rb") as corrupted:
                corrupted.seek(40)
                return digest_tail(corrupted, prefix)

        with patch.object(migration, "digest_tail", hash_corrupted_tail):
            with self.assertRaisesRegex(ValueError, "SHA-256 differs"):
                self.migrate(self.original)
        self.assertEqual(list(self.output.iterdir()), [])
        self.assertEqual(self.original.read_bytes(), old_file())

    def test_ledger_sync_failure_reports_confirmed_output_and_hashes(self):
        stderr = io.StringIO()
        original_fsync = os.fsync

        def fail_ledger_sync(fd):
            if os.fstat(fd).st_ino == self.ledger.stat().st_ino:
                raise OSError("ledger sync failed")
            original_fsync(fd)

        with patch.object(migration.os, "fsync", fail_ledger_sync), redirect_stderr(stderr):
            with self.assertRaisesRegex(ValueError, "cannot record conversion"):
                self.migrate(self.original)
        destination = self.output / self.original.name
        self.assertIn("Output confirmed but ledger entry not recorded", stderr.getvalue())
        for path in (self.original, destination):
            self.assertIn(str(path), stderr.getvalue())
            self.assertIn(hashlib.sha256(path.read_bytes()).hexdigest(), stderr.getvalue())

    def test_cli_rejects_unusable_minase_before_writing(self):
        binary = self.root / "minase"
        binary.write_bytes(b"not executable")
        argv = ["migrate", "--minase", str(binary), "--ledger", str(self.ledger),
                "--output-dir", str(self.output), str(self.original)]
        with patch("sys.argv", argv), redirect_stderr(io.StringIO()) as stderr:
            with self.assertRaises(SystemExit) as error:
                migration.main()
        self.assertEqual(error.exception.code, 1)
        self.assertIn("not an executable regular file", stderr.getvalue())
        self.assertEqual(list(self.output.iterdir()), [])

    def test_inspect_mismatch_leaves_only_successful_conversions(self):
        second = self.root / "second.mnsd"
        second.write_bytes(old_file())
        correct = inspect_lishogi(second)
        for key, wrong in [("rule_set", correct.replace("lion-counter:unconditional-non-lion", "lion-counter:protected")),
                           ("games", correct.replace("games: 2", "games: 0")),
                           ("entries", correct.replace("entries: 8", "entries: 0"))]:
            with self.subTest(key=key):
                def inspect(_):
                    return wrong if (self.output / self.original.name).exists() else correct

                with self.assertRaisesRegex(ValueError, f"inspect {key}"):
                    self.migrate(self.original, second, inspect=inspect)
                first = self.output / self.original.name
                self.assertEqual(set(self.output.iterdir()), {self.ledger, first})
                self.assertEqual(json.loads(self.ledger.read_text())["output_path"], str(first))
                self.ledger.unlink()
                first.unlink()


if __name__ == "__main__":
    unittest.main()
