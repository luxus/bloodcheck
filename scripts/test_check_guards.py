#!/usr/bin/env python3
"""Unit tests for scripts/check_guards.py."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_guards  # noqa: E402

REV_A = "381a56ccf2617dfb7d5e99d33e6a6fd2d577473e"
REV_B = "d927ed030fba6840c427fa7cb0f1941cdb8ef5b5"


def _write(root: Path, rel: str, content: str) -> None:
    target = root / rel
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(content, encoding="utf-8")


class CheckGuardsTest(unittest.TestCase):
    def _make_clean_repo(self, root: Path) -> None:
        _write(root, "Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n")
        for crate in check_guards.LIBRARY_CRATES:
            _write(root, f"crates/{crate}/Cargo.toml", f'[package]\nname = "{crate}"\n')
            _write(root, f"crates/{crate}/src/lib.rs", "pub fn ok() {}\n")
        _write(
            root,
            "crates/bargain-overlay/Cargo.toml",
            f'[package]\nname = "bargain-overlay"\n[dependencies]\n'
            f'rune = {{ git = "https://github.com/anomalyco/rune", rev = "{REV_A}" }}\n',
        )
        _write(
            root,
            "crates/bargain-overlay/src/main.rs",
            '#! [cfg_attr(not(debug_assertions), windows_subsystem = "windows")]\n'
            "fn main() {\n    std::thread::spawn(move || {\n        std::thread::sleep(std::time::Duration::from_secs(1));\n    });\n}\n",
        )

    def test_clean_repo_passes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._make_clean_repo(root)
            self.assertEqual(check_guards.run_all_checks(root), [])

    def test_rune_rev_pin_fails_on_mismatch_and_missing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._make_clean_repo(root)
            _write(
                root,
                "Cargo.toml",
                f'[patch.crates-io]\nwinit = {{ git = "https://github.com/anomalyco/rune", rev = "{REV_B}" }}\n',
            )
            errors = check_guards.check_rune_rev_pin(root)
            self.assertTrue(any("multiple anomalyco/rune revisions" in e for e in errors))

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _write(root, "Cargo.toml", "[workspace]\n")
            errors = check_guards.check_rune_rev_pin(root)
            self.assertTrue(any("no anomalyco/rune" in e for e in errors))

    def test_crate_boundaries_reject_cross_and_rune_deps(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._make_clean_repo(root)
            _write(
                root,
                "crates/bargain-parser/Cargo.toml",
                '[package]\nname = "bargain-parser"\n[dependencies]\nbargain-trade = { path = "../bargain-trade" }\nrune-core = "0.1"\n',
            )
            errors = check_guards.check_crate_boundaries(root)
            self.assertEqual(len(errors), 2)

    def test_no_ui_tests_rejects_dir_and_attribute(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._make_clean_repo(root)
            _write(root, "crates/bargain-overlay/tests/smoke.rs", "")
            _write(root, "crates/bargain-overlay/src/extra.rs", "#[test]\nfn nope() {}\n")
            errors = check_guards.check_no_ui_tests(root)
            self.assertEqual(len(errors), 2)

    def test_event_loop_guard_blocks_outside_worker_and_allows_worker_doc(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._make_clean_repo(root)
            _write(
                root,
                "crates/bargain-overlay/src/io.rs",
                "/// Worker body: background read.\n"
                "fn bg() {\n    let _ = std::fs::File::open(\"a\");\n}\n"
                "fn ui() {\n    let _ = std::thread::sleep(std::time::Duration::from_millis(1));\n}\n",
            )
            errors = check_guards.check_event_loop_guards(root)
            self.assertEqual(len(errors), 1)
            self.assertIn("thread::sleep(", errors[0])

    def test_private_strings_detects_personal_path_tailnet_and_cgnat(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._make_clean_repo(root)
            _write(
                root,
                "crates/bargain-parser/src/lib.rs",
                'const P: &str = "/home/alice/secret";\n'
                'const H: &str = "box.internal.ts.net";\n'
                'const I: &str = "100.64.1.2";\n'
                'const OK: &str = "/home/player/demo";\n',
            )
            errors = check_guards.check_private_strings(root)
            self.assertEqual(len(errors), 3)

    def test_file_size_and_folder_shape_limits(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._make_clean_repo(root)
            _write(root, "crates/bargain-parser/src/big.rs", "\n" * (check_guards.FILE_SIZE_LIMIT + 1))
            for idx in range(check_guards.MAX_DIR_RS_FILES + 1):
                _write(root, f"crates/bargain-trade/src/m{idx}.rs", "")
            self.assertEqual(len(check_guards.check_file_sizes(root)), 1)
            self.assertEqual(len(check_guards.check_folder_shapes(root)), 1)

    def test_windows_gui_subsystem_guard(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._make_clean_repo(root)
            _write(root, "crates/bargain-overlay/src/main.rs", "fn main() {}\n")
            errors = check_guards.check_windows_gui_subsystem(root)
            self.assertEqual(len(errors), 1)
            self.assertIn("windows_subsystem", errors[0])


if __name__ == "__main__":
    unittest.main()
