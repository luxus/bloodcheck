#!/usr/bin/env python3
"""Sync GGG trade2 stats JSON and EE2 PoE 2 alternate stat matchers (`stat_aliases.json`)."""

from __future__ import annotations

import argparse
import json
import re
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GGG_STATS_URL = "https://www.pathofexile.com/api/trade2/data/stats"
EE2_STATS_URL = "https://raw.githubusercontent.com/Kvan7/Exiled-Exchange-2/master/renderer/public/data/en/stats.ndjson"
TRADE2_STATS_PATH = ROOT / "crates" / "bargain-parser" / "data" / "trade2_stats.json"
STAT_ALIASES_PATH = ROOT / "crates" / "bargain-parser" / "data" / "stat_aliases.json"
ANOINTMENTS_PATH = ROOT / "crates" / "bargain-parser" / "data" / "anointments.json"
USER_AGENT = "bargain_poe2/0.1 (stat-sync)"


def fetch_text(url: str) -> str:
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=30) as resp:
        return resp.read().decode("utf-8")


def extract_aliases(ndjson_text: str) -> list[dict[str, object]]:
    aliases: list[dict[str, object]] = []
    seen: set[tuple[str, tuple[str, ...], object, bool]] = set()

    for line in ndjson_text.splitlines():
        line = line.strip()
        if not line:
            continue
        doc = json.loads(line)
        records = doc["stats"] if isinstance(doc.get("stats"), list) else [doc]
        for rec in records:
            trade = rec.get("trade") or {}
            if trade.get("option"):
                continue
            ids = trade.get("ids") or {}
            if not isinstance(ids, dict):
                continue
            ref = (rec.get("ref") or "").strip()
            suffixes = sorted(
                {
                    tid.split(".", 1)[1]
                    for bucket, lst in ids.items()
                    if bucket != "pseudo" and isinstance(lst, list)
                    for tid in lst
                    if isinstance(tid, str) and "." in tid and tid.split(".", 1)[1].startswith("stat_")
                }
            )
            if not suffixes:
                continue
            ref_norm = re.sub(r"\s+", " ", ref.lower()).strip()
            for matcher in rec.get("matchers") or []:
                ms = (matcher.get("string") or "").strip()
                if not ms:
                    continue
                ms_norm = re.sub(r"\s+", " ", ms.lower()).strip()
                val = matcher.get("value") if "#" not in ms else None
                neg = bool(matcher.get("negate", False))
                if ms_norm == ref_norm and val is None and not neg:
                    continue
                key = (ms_norm, tuple(suffixes), val, neg)
                if key in seen:
                    continue
                seen.add(key)
                item: dict[str, object] = {"m": ms, "s": suffixes}
                if val is not None:
                    item["v"] = val
                if neg:
                    item["n"] = True
                aliases.append(item)

    aliases.sort(key=lambda a: (str(a["m"]).lower(), list(a["s"])))  # type: ignore[arg-type]
    return aliases


def extract_anointments(ndjson_text: str) -> dict[str, list[int]]:
    anoints: dict[str, list[int]] = {}
    for line in ndjson_text.splitlines():
        line = line.strip()
        if not line:
            continue
        doc = json.loads(line)
        records = doc["stats"] if isinstance(doc.get("stats"), list) else [doc]
        for rec in records:
            if (rec.get("ref") or "").strip() != "Allocates #":
                continue
            for matcher in rec.get("matchers") or []:
                ms = (matcher.get("string") or "").strip()
                oils = matcher.get("oils")
                if not ms.startswith("Allocates ") or not isinstance(oils, str):
                    continue
                notable = ms[len("Allocates ") :].strip().lower()
                parts = [int(p) for p in oils.split(",") if p.strip().isdigit()]
                if notable and len(parts) == 3 and all(0 <= p <= 12 for p in parts):
                    anoints[notable] = parts
    return dict(sorted(anoints.items()))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aliases-only", action="store_true", help="skip refreshing trade2_stats.json")
    args = parser.parse_args()

    if not args.aliases_only:
        raw_ggg = fetch_text(GGG_STATS_URL)
        parsed = json.loads(raw_ggg)
        total = sum(len(g.get("entries", [])) for g in parsed.get("result", []))
        if total < 500:
            raise SystemExit(f"refusing truncated trade2 stats payload ({total} entries)")
        TRADE2_STATS_PATH.write_text(
            json.dumps(parsed, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
        print(f"updated {TRADE2_STATS_PATH.relative_to(ROOT)} ({total} entries)")

    raw_ee2 = fetch_text(EE2_STATS_URL)
    aliases = extract_aliases(raw_ee2)
    if len(aliases) < 100:
        raise SystemExit(f"refusing unexpectedly small alias set ({len(aliases)} aliases)")
    STAT_ALIASES_PATH.write_text(
        json.dumps(aliases, separators=(",", ":"), ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    print(f"updated {STAT_ALIASES_PATH.relative_to(ROOT)} ({len(aliases)} aliases)")

    anointments = extract_anointments(raw_ee2)
    if len(anointments) < 20:
        raise SystemExit(f"refusing unexpectedly small anointment set ({len(anointments)})")
    ANOINTMENTS_PATH.write_text(
        json.dumps(anointments, separators=(",", ":"), ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    print(f"updated {ANOINTMENTS_PATH.relative_to(ROOT)} ({len(anointments)} anointments)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
