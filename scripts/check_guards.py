#!/usr/bin/env python3
"""Static architecture, threading, hygiene, and no-UI-tests guardrails for bargain_poe2."""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

FILE_SIZE_LIMIT = 1500
MAX_DIR_RS_FILES = 40
RUNE_REPO_MARKER = "anomalyco/rune"
REV_HEX_RE = re.compile(r"^[0-9a-f]{40}$")
TAILNET_RE = re.compile(r"\b[a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:\.[a-z0-9-]+)*\.ts\.net\b", re.IGNORECASE)
CGNAT_IPV4_RE = re.compile(r"\b100\.(?:6[4-9]|[7-9]\d|1[01]\d|12[0-7])\.\d{1,3}\.\d{1,3}\b")
HOME_PATH_RE = re.compile(r"/home/([A-Za-z0-9._-]+)")
ALLOWED_HOME_USERS = frozenset({"player", "user", "runner", "builder", "example"})

LIBRARY_CRATES = ("bargain-parser", "bargain-trade", "bargain-platform")
ALL_CRATES = (*LIBRARY_CRATES, "bargain-overlay")

BLOCKING_PATTERNS: tuple[tuple[str, str], ...] = (
    ("File::open(", "blocking file open on the event loop; move to a worker"),
    ("File::create(", "blocking file create on the event loop; move to a worker"),
    ("OpenOptions::new(", "blocking file open on the event loop; move to a worker"),
    ("fs::read", "blocking fs read on the event loop; move to a worker"),
    ("fs::write", "blocking fs write on the event loop; move to a worker"),
    ("TcpStream::connect(", "blocking network call on the event loop; move to a worker"),
    ("Command::new(", "blocking process spawn on the event loop; move to a worker"),
    ("thread::sleep(", "blocking sleep on the event loop; move to a worker"),
)


def _strip_comments_and_strings(line: str) -> str:
    no_line_comment = line.split("//", 1)[0]
    return re.sub(r'"(?:\\.|[^"\\])*"', '""', no_line_comment)


def _iter_git_entries(obj: object) -> list[dict[str, object]]:
    found: list[dict[str, object]] = []
    if isinstance(obj, dict):
        git = obj.get("git")
        if isinstance(git, str) and RUNE_REPO_MARKER in git:
            found.append(obj)
        for value in obj.values():
            found.extend(_iter_git_entries(value))
    elif isinstance(obj, list):
        for item in obj:
            found.extend(_iter_git_entries(item))
    return found


def check_rune_rev_pin(root: Path) -> list[str]:
    manifests = [root / "Cargo.toml", *sorted((root / "crates").glob("*/Cargo.toml"))]
    revs: dict[str, set[str]] = {}
    errors: list[str] = []

    for manifest in manifests:
        if not manifest.is_file():
            continue
        rel = str(manifest.relative_to(root))
        try:
            data = tomllib.loads(manifest.read_text(encoding="utf-8"))
        except (OSError, tomllib.TOMLDecodeError) as exc:
            errors.append(f"{rel}: failed to parse TOML: {exc}")
            continue

        for entry in _iter_git_entries(data):
            rev = entry.get("rev")
            if not isinstance(rev, str) or not REV_HEX_RE.match(rev):
                errors.append(f"{rel}: anomalyco/rune dependency must pin a 40-char hex rev, got {rev!r}")
                continue
            revs.setdefault(rev, set()).add(rel)

    if not revs and not errors:
        errors.append("no anomalyco/rune git dependencies found to verify rev pin")
    elif len(revs) > 1:
        summary = ", ".join(f"{rev[:10]} ({', '.join(sorted(files))})" for rev, files in sorted(revs.items()))
        errors.append(f"multiple anomalyco/rune revisions pinned: {summary}")
    return errors


def check_crate_boundaries(root: Path) -> list[str]:
    errors: list[str] = []
    for crate in LIBRARY_CRATES:
        manifest = root / "crates" / crate / "Cargo.toml"
        if not manifest.is_file():
            errors.append(f"crates/{crate}/Cargo.toml: missing crate manifest")
            continue
        rel = str(manifest.relative_to(root))
        try:
            data = tomllib.loads(manifest.read_text(encoding="utf-8"))
        except (OSError, tomllib.TOMLDecodeError) as exc:
            errors.append(f"{rel}: failed to parse TOML: {exc}")
            continue

        dep_tables = [data.get("dependencies", {})]
        targets = data.get("target", {})
        if isinstance(targets, dict):
            for cfg in targets.values():
                if isinstance(cfg, dict):
                    dep_tables.append(cfg.get("dependencies", {}))

        for table in dep_tables:
            if not isinstance(table, dict):
                continue
            for dep_name in table:
                if dep_name.startswith("bargain-") or dep_name == "rune" or dep_name.startswith("rune-"):
                    errors.append(f"{rel}: library crate `{crate}` must not depend on `{dep_name}`")
    return errors


def check_no_ui_tests(root: Path) -> list[str]:
    overlay_dir = root / "crates" / "bargain-overlay"
    if not overlay_dir.is_dir():
        return []
    errors: list[str] = []
    tests_dir = overlay_dir / "tests"
    if tests_dir.exists():
        errors.append("crates/bargain-overlay/tests: automated UI tests are forbidden in bargain-overlay")

    src_dir = overlay_dir / "src"
    if src_dir.is_dir():
        for path in sorted(src_dir.rglob("*.rs")):
            rel = str(path.relative_to(root))
            for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                code = _strip_comments_and_strings(line)
                if re.search(r"#\[\s*(?:test|cfg\s*\(\s*test\s*\))", code):
                    errors.append(f"{rel}:{lineno}: automated tests are forbidden in bargain-overlay")
    return errors


def check_event_loop_guards(root: Path) -> list[str]:
    src_dir = root / "crates" / "bargain-overlay" / "src"
    if not src_dir.is_dir():
        return []
    errors: list[str] = []

    for path in sorted(src_dir.rglob("*.rs")):
        rel = str(path.relative_to(root))
        lines = path.read_text(encoding="utf-8").splitlines()
        brace_depth = 0
        pending_worker_doc = False
        pending_worker_block = False
        worker_depths: list[int] = []

        for lineno, raw_line in enumerate(lines, 1):
            stripped = raw_line.strip()
            if stripped.startswith("///") and "Worker body" in stripped:
                pending_worker_doc = True

            code = _strip_comments_and_strings(raw_line)
            if "thread::spawn(" in code or "spawn_worker(" in code:
                pending_worker_block = True

            if (pending_worker_doc and re.search(r"\bfn\s+\w+", code)) or pending_worker_block:
                if "{" in code:
                    worker_depths.append(brace_depth + 1)
                    pending_worker_doc = False
                    pending_worker_block = False

            in_worker = bool(worker_depths)
            if not in_worker:
                for needle, reason in BLOCKING_PATTERNS:
                    if needle in code:
                        errors.append(f"{rel}:{lineno}: `{needle}` — {reason}")

            brace_depth += code.count("{") - code.count("}")
            while worker_depths and brace_depth < worker_depths[-1]:
                worker_depths.pop()

    return errors


def private_strings_in_text(rel: str, raw: str, *, strip_cfg_test: bool) -> list[str]:
    text = raw.split("#[cfg(test)]", 1)[0] if strip_cfg_test else raw
    errors: list[str] = []
    for lineno, line in enumerate(text.splitlines(), 1):
        for match in TAILNET_RE.finditer(line):
            host = match.group(0)
            if not host.lower().endswith(".example.ts.net") and host.lower() != "example.ts.net":
                errors.append(f"{rel}:{lineno}: private tailnet hostname `{host}`")
        for match in CGNAT_IPV4_RE.finditer(line):
            errors.append(f"{rel}:{lineno}: private CGNAT/Tailscale IP `{match.group(0)}`")
        for match in HOME_PATH_RE.finditer(line):
            user = match.group(1)
            if user.lower() not in ALLOWED_HOME_USERS:
                errors.append(
                    f"{rel}:{lineno}: personal home path `{match.group(0)}` "
                    "(use a generic placeholder such as `/home/player`)"
                )
    return errors


def check_private_strings(root: Path) -> list[str]:
    errors: list[str] = []
    for crate in ALL_CRATES:
        src_dir = root / "crates" / crate / "src"
        if not src_dir.is_dir():
            continue
        for path in sorted(src_dir.rglob("*.rs")):
            rel = str(path.relative_to(root))
            errors.extend(private_strings_in_text(rel, path.read_text(encoding="utf-8"), strip_cfg_test=True))

    scripts_dir = root / "scripts"
    if scripts_dir.is_dir():
        for path in sorted(scripts_dir.rglob("*")):
            if not path.is_file() or path.name == "check_guards.py" or path.name.startswith("test_"):
                continue
            if path.suffix not in (".py", ".sh", ".ps1", ".mjs", ".js", ".ts", ".json", ""):
                continue
            try:
                content = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            rel = str(path.relative_to(root))
            errors.extend(private_strings_in_text(rel, content, strip_cfg_test=False))
    return errors


def check_file_sizes(root: Path) -> list[str]:
    errors: list[str] = []
    for crate in ALL_CRATES:
        src_dir = root / "crates" / crate / "src"
        if not src_dir.is_dir():
            continue
        for path in sorted(src_dir.rglob("*.rs")):
            line_count = len(path.read_text(encoding="utf-8").splitlines())
            if line_count > FILE_SIZE_LIMIT:
                rel = path.relative_to(root)
                errors.append(f"{rel}: {line_count} lines exceeds limit {FILE_SIZE_LIMIT}")
    return errors


def check_folder_shapes(root: Path) -> list[str]:
    errors: list[str] = []
    for crate in ALL_CRATES:
        src_dir = root / "crates" / crate / "src"
        if not src_dir.is_dir():
            continue
        dirs = [src_dir, *(p for p in sorted(src_dir.rglob("*")) if p.is_dir())]
        for directory in dirs:
            count = sum(1 for p in directory.iterdir() if p.is_file() and p.suffix == ".rs")
            if count > MAX_DIR_RS_FILES:
                rel = directory.relative_to(root)
                errors.append(f"{rel}: {count} `.rs` files exceeds limit {MAX_DIR_RS_FILES}")
    return errors


def check_windows_gui_subsystem(root: Path) -> list[str]:
    main_rs = root / "crates" / "bargain-overlay" / "src" / "main.rs"
    if not main_rs.is_file():
        return []
    text = main_rs.read_text(encoding="utf-8")
    if 'windows_subsystem = "windows"' not in text:
        return [
            "crates/bargain-overlay/src/main.rs: must set `windows_subsystem = \"windows\"` "
            "for release builds so Windows does not spawn a console window (issue #10)"
        ]
    return []


def run_all_checks(root: Path) -> list[str]:
    errors: list[str] = []
    errors.extend(check_rune_rev_pin(root))
    errors.extend(check_crate_boundaries(root))
    errors.extend(check_no_ui_tests(root))
    errors.extend(check_event_loop_guards(root))
    errors.extend(check_windows_gui_subsystem(root))
    errors.extend(check_private_strings(root))
    errors.extend(check_file_sizes(root))
    errors.extend(check_folder_shapes(root))
    return errors


def main() -> int:
    errors = run_all_checks(ROOT)
    if errors:
        print("guardrails check failed:", file=sys.stderr)
        for err in errors:
            print(f"  {err}", file=sys.stderr)
        return 1
    print("guardrails check passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
