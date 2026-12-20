#!/usr/bin/env python3
"""Fail-closed dependency budget gate for `bargain-overlay`'s normal build graph."""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

FORBIDDEN_CRATES = frozenset(
    {
        "webkit2gtk",
        "webkit2gtk-sys",
        "wry",
        "tao",
        "tauri",
        "cef",
        "cef-sys",
        "openssl-sys",
        "native-tls",
        "symphonia",
        "symphonia-core",
        "rquickjs",
        "zstd-sys",
    }
)

ANSI_ESCAPE = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
PACKAGE_LINE = re.compile(r"^([^\s]+)\s+v[^\s]+(?:\s+\([^)]+\))?(?:\s+(.*))?$")


def check_tree_lines(lines: list[str]) -> list[str]:
    seen_packages = 0
    problems: list[str] = []
    for raw in lines:
        line = ANSI_ESCAPE.sub("", raw).strip()
        if line.endswith(" (*)"):
            line = line[:-4].strip()
        if not line:
            continue
        match = PACKAGE_LINE.match(line)
        if not match:
            continue
        seen_packages += 1
        name = match.group(1)
        if name in FORBIDDEN_CRATES:
            problems.append(f"forbidden crate in bargain-overlay dependency graph: {name}")
    if seen_packages == 0:
        raise ValueError("dep-budget check: cargo tree produced no packages")
    return problems


def run_cargo_tree(repo_root: Path) -> list[str]:
    proc = subprocess.run(
        [
            "cargo",
            "tree",
            "--locked",
            "--color",
            "never",
            "-p",
            "bargain-overlay",
            "--edges",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{p} {f}",
        ],
        cwd=repo_root,
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(proc.stderr.strip() or "cargo tree failed")
    return proc.stdout.splitlines()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--tree-file",
        help="Inspect a saved cargo-tree output file instead of running cargo",
    )
    parser.add_argument("--repo", default=".", help="Repository root for cargo tree")
    args = parser.parse_args(argv)

    try:
        if args.tree_file:
            lines = Path(args.tree_file).read_text(encoding="utf-8").splitlines()
        else:
            lines = run_cargo_tree(Path(args.repo).resolve())
        problems = check_tree_lines(lines)
    except (OSError, RuntimeError, ValueError) as error:
        print(error, file=sys.stderr)
        return 2

    if problems:
        print("dependency budget check failed:", file=sys.stderr)
        for problem in problems:
            print(f"  {problem}", file=sys.stderr)
        return 1
    print("dependency budget check passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
