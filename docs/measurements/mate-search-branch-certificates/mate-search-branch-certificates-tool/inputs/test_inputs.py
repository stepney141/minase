import csv
import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from compare_lines import compare_files
from usi_puzzle import write_puzzle


class PuzzleTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.records = root / 'records.json'
        self.source = root / 'matenro.json'
        self.out = root / 'puzzle.txt'
        self.sfen = '12/12/12/12/12/12/12/12/12/12/12/12 b - 1'
        self.source.write_text(json.dumps({'id': 'tumechu16', 'sfen': self.sfen}))
        self.record = dict(id='matenro', rules='JCSA', moves=['2b1b', '2e1d+'],
                           replay_verified=True, shortest=None,
                           stages=[dict(name='exists', plies=4), dict(name='upper', plies=2),
                                   dict(name='main_line', plies=8)])

    def convert(self, problem='matenro'):
        self.records.write_text(json.dumps({'records': [self.record]}))
        return write_puzzle(self.records, problem, self.source, self.out)

    def test_unconfirmed_upper_from_json_uses_last_upper_stage(self):
        self.assertEqual(self.convert(), 2)
        self.assertEqual(self.out.read_text(), f'{self.sfen}\n2b1b\n2e1d+\n')

    def test_csv_uses_matching_id_and_accepts_exists_stage(self):
        self.source = self.source.with_suffix('.csv')
        self.source.write_text(f'id,sfen\nother,wrong\nlong12,{self.sfen}\n')
        self.record.update(id='long12', moves=['2b1b'], stages=[dict(name='exists', plies=1)])
        self.assertEqual(self.convert('long12'), 1)
        self.assertEqual(self.out.read_text(), f'{self.sfen}\n2b1b\n')

    def test_rejects_unusable_records_without_creating_output(self):
        valid = self.record
        for changes in (dict(replay_verified=False), dict(rules='other'), dict(moves=[]),
                        dict(stages=[dict(name='exists', plies=2), dict(name='upper', plies=4)]),
                        dict(stages=[dict(name='shortest', plies=2)]), dict(id='other')):
            with self.subTest(changes=changes):
                self.record = valid | changes
                with self.assertRaises(ValueError):
                    self.convert()
                self.assertFalse(self.out.exists())

    def test_missing_csv_id_does_not_create_output(self):
        self.source = self.source.with_suffix('.csv')
        self.source.write_text('id,sfen\nother,wrong\n')
        with self.assertRaises(ValueError):
            self.convert()
        self.assertFalse(self.out.exists())

    def test_existing_output_is_not_overwritten(self):
        self.out.write_text('keep me\n')
        with self.assertRaises(FileExistsError):
            self.convert()
        self.assertEqual(self.out.read_text(), 'keep me\n')


class CompareTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.paths = [root / name for name in ('a.line', 'a.list', 'b.line', 'b.list')]
        self.out = root / 'comparison.csv'

    def compare(self, line_a, list_a, line_b, list_b):
        for path, rows in zip(self.paths, (line_a, list_a, line_b, list_b), strict=True):
            path.write_text(''.join(json.dumps(row) + '\n' for row in rows))
        return compare_files(*self.paths, self.out)

    def test_compares_branches_only_at_matching_positions_and_reports_swapped_moves(self):
        x, y, z = '13,12,144,0', '13,11,144,0', '13,10,144,0'
        line_a = [dict(ply=1, move=x, position='P'), dict(ply=2, move=x, position='Q'),
                  dict(ply=3, move=z, position='R')]
        line_b = [dict(ply=1, move=x, position='P'), dict(ply=2, move=y, position='Q'),
                  dict(ply=3, move=z, position='S'), dict(ply=4, move=x, position='T')]
        list_a = [dict(ply=1, move=y, deadline_ply=2), dict(ply=2, move=y, deadline_ply=2),
                  dict(ply=3, move=x, deadline_ply=2)]
        list_b = [dict(ply=1, move=y, deadline_ply=3), dict(ply=1, move=z, deadline_ply=3),
                  dict(ply=2, move=x, deadline_ply=3), dict(ply=3, move=x, deadline_ply=3)]
        self.assertEqual(self.compare(line_a, list_a, line_b, list_b), {
            'plies_a': 3, 'plies_b': 4, 'position_and_move_match': 1, 'position_only_match': 1,
            'position_mismatch': 2, 'first_mismatch_ply': 2, 'different_move_plies': [2],
            'branches_a': 3, 'branches_b': 4, 'common_branches': 1,
            'only_a': [dict(ply=2, move=y), dict(ply=3, move=x)],
            'only_b': [dict(ply=1, move=z), dict(ply=2, move=x), dict(ply=3, move=x)],
            'line_a_in_branches_b': [dict(ply=2, move=x)],
            'line_b_in_branches_a': [dict(ply=2, move=y)],
        })
        with self.out.open(newline='') as f:
            self.assertEqual(list(csv.reader(f)), [
                ['ply', 'move', 'in_a', 'in_b', 'position_match'],
                ['1', z, 'False', 'True', 'True'], ['1', y, 'True', 'True', 'True'],
                ['2', y, 'True', 'False', 'True'], ['2', x, 'False', 'True', 'True'],
                ['3', x, 'True', 'True', 'False'],
            ])

    def test_identical_lines_with_empty_branch_lists_have_no_mismatch(self):
        line = [dict(ply=1, move='13,12,144,0', position='P')]
        result = self.compare(line, [], line, [])
        self.assertIsNone(result['first_mismatch_ply'])
        self.assertEqual(result['position_and_move_match'], 1)
        self.assertEqual(result['common_branches'], 0)

    def test_rejects_missing_fields_and_line_ply_gaps_without_writing_csv(self):
        line = [dict(ply=1, move='13,12,144,0', position='P')]
        for bad_line, bad_list in (
            ([dict(ply=1, move='13,12,144,0')], []),
            (line + [dict(ply=3, move='13,12,144,0', position='Q')], []),
            (line, [dict(ply=1, move='13,11,144,0')]),
            (line, [dict(ply=2, move='13,11,144,0', deadline_ply=1)]),
        ):
            with self.subTest(line=bad_line, branches=bad_list):
                with self.assertRaises(ValueError):
                    self.compare(bad_line, bad_list, line, [])
                self.assertFalse(self.out.exists())
