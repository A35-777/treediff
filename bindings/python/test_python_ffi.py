import unittest
from treediff_py import TreediffEngine


class TestTreediffPythonFFI(unittest.TestCase):
    def test_diff_move_and_rename_in_process(self) -> None:
        eng = TreediffEngine()
        left = "def foo(x):\n    y = x + 1\n    return y * 2\n\ndef bar():\n    return 9\n"
        right = "def bar():\n    return 9\n\ndef foo_v2(val):\n    res = val + 1\n    return res * 2\n"
        data = eng.diff(left, right, language="python")
        self.assertEqual(data["schema_version"], "1.0")
        self.assertEqual(data["language"], "python")
        self.assertFalse(data["identical"])
        self.assertTrue(data["stats"]["reconstruction_verified"])
        self.assertGreaterEqual(data["stats"]["moved_blocks"], 1)


if __name__ == "__main__":
    unittest.main()
