import io
import unittest
from contextlib import redirect_stderr

from tests.strict_run import run


class StrictRunTests(unittest.TestCase):
    def test_successful_suite_returns_zero(self):
        class Cases(unittest.TestCase):
            def test_success(self):
                pass

        with redirect_stderr(io.StringIO()):
            self.assertEqual(run(unittest.defaultTestLoader.loadTestsFromTestCase(Cases)), 0)

    def test_skipped_test_is_reported_and_rejected(self):
        class Cases(unittest.TestCase):
            def test_success(self):
                pass

            @unittest.skip("strict runner skip reason")
            def test_skipped_case(self):
                pass

        stderr = io.StringIO()
        with redirect_stderr(stderr):
            self.assertNotEqual(run(unittest.defaultTestLoader.loadTestsFromTestCase(Cases)), 0)
        self.assertIn("test_skipped_case", stderr.getvalue())
        self.assertIn("strict runner skip reason", stderr.getvalue())

    def test_assertion_failure_returns_nonzero(self):
        class Cases(unittest.TestCase):
            def test_failure(self):
                assert False, "test assertion failed"

        with redirect_stderr(io.StringIO()):
            self.assertNotEqual(run(unittest.defaultTestLoader.loadTestsFromTestCase(Cases)), 0)

    def test_error_returns_nonzero(self):
        class Cases(unittest.TestCase):
            def test_error(self):
                raise RuntimeError("test error")

        with redirect_stderr(io.StringIO()):
            self.assertNotEqual(run(unittest.defaultTestLoader.loadTestsFromTestCase(Cases)), 0)

    def test_expected_failure_returns_nonzero(self):
        class Cases(unittest.TestCase):
            @unittest.expectedFailure
            def test_failure(self):
                self.assertEqual(1, 2)

        with redirect_stderr(io.StringIO()):
            self.assertNotEqual(run(unittest.defaultTestLoader.loadTestsFromTestCase(Cases)), 0)

    def test_unexpected_success_returns_nonzero(self):
        class Cases(unittest.TestCase):
            @unittest.expectedFailure
            def test_success(self):
                pass

        with redirect_stderr(io.StringIO()):
            self.assertNotEqual(run(unittest.defaultTestLoader.loadTestsFromTestCase(Cases)), 0)

    def test_empty_suite_returns_nonzero(self):
        with redirect_stderr(io.StringIO()):
            self.assertNotEqual(run(unittest.TestSuite()), 0)
