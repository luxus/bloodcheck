#!/usr/bin/env python3
"""Unit tests for scripts/check_dep_budget.py."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_dep_budget  # noqa: E402


class CheckDepBudgetTest(unittest.TestCase):
    def test_clean_tree_passes(self) -> None:
        lines = [
            "bargain-overlay v0.1.0 (/home/player/bargain_poe2/crates/bargain-overlay)",
            "rune v0.0.1 (https://github.com/anomalyco/rune?rev=381a56cc#381a56cc) dbus,full-runtime",
        ]
        self.assertEqual(check_dep_budget.check_tree_lines(lines), [])

    def test_empty_tree_fails_closed(self) -> None:
        with self.assertRaises(ValueError):
            check_dep_budget.check_tree_lines([])

    def test_forbidden_crate_is_rejected(self) -> None:
        lines = [
            "bargain-overlay v0.1.0",
            "webkit2gtk-sys v2.0.1",
            "openssl-sys v0.9.100 (*)",
        ]
        problems = check_dep_budget.check_tree_lines(lines)
        self.assertEqual(len(problems), 2)
        self.assertTrue(any("webkit2gtk-sys" in p for p in problems))
        self.assertTrue(any("openssl-sys" in p for p in problems))


if __name__ == "__main__":
    unittest.main()
