"""入力面の照合に使う固定局面と検査を共有する。"""

import json
from pathlib import Path

import numpy as np
import torch

from minase_zero.encoding import encode_planes


class EncodingFixture:
    @classmethod
    def setUpClass(cls) -> None:
        fixture = Path(__file__).resolve().parents[4] / "crates/minase/tests/fixtures/nn-positions.jsonl"
        cls.fixtures = [json.loads(line) for line in fixture.read_text(encoding="utf-8").splitlines()]
        cls.previous_threads = torch.get_num_threads()
        torch.set_num_threads(4)
        cls.boards = np.zeros((len(cls.fixtures), 144), dtype=np.uint8)
        cls.sides = np.empty(len(cls.fixtures), dtype=np.uint8)
        cls.lions = np.empty(len(cls.fixtures), dtype=np.uint8)
        for index, fixture in enumerate(cls.fixtures):
            cls.sides[index] = int(fixture["side_to_move"] == "white")
            cls.lions[index] = 255 if fixture["lion_capture"] is None else fixture["lion_capture"]
            for square, piece in enumerate(fixture["board"]):
                if piece is not None:
                    color, kind, promoted = piece
                    # recordsの駒コードの仕様式で変換する。面の期待値はfixtureのinputだけから得る。
                    cls.boards[index, square] = 1 + kind + 29 * int(promoted) + 64 * color

    @classmethod
    def tearDownClass(cls) -> None:
        torch.set_num_threads(cls.previous_threads)

    def check_fixture_input_planes(self, device: torch.device) -> None:
        self.assertEqual(len(self.fixtures), 288)
        actual = encode_planes(*(torch.from_numpy(array).to(device) for array in (self.boards, self.sides, self.lions)))
        self.assertEqual(actual.shape, (288, 159, 12, 12))
        self.assertEqual(actual.dtype, torch.float32)
        self.assertEqual(actual.device.type, device.type)
        self.assertTrue(torch.all((actual == 0) | (actual == 1)))
        flat = actual.reshape(288, -1)
        for index, fixture in enumerate(self.fixtures):
            with self.subTest(position=index):
                self.assertEqual(flat[index].nonzero().flatten().tolist(), fixture["input"])
