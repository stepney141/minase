"""CUDAで固定局面の入力面を照合する。"""

import unittest

import torch

from tests.encoding_fixture import EncodingFixture


class CudaEncodingTests(EncodingFixture, unittest.TestCase):
    def test_all_fixture_input_planes_on_cuda(self) -> None:
        self.check_fixture_input_planes(torch.device("cuda"))
