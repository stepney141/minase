"""テストが1件以上走り、すべて成功したときだけ終了コード0を返す。"""

import unittest


def run(suite: unittest.TestSuite) -> int:
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    if not result.testsRun or not result.wasSuccessful() or result.skipped or result.expectedFailures:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(run(unittest.defaultTestLoader.discover("tests", top_level_dir=".")))
