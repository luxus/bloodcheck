#!/usr/bin/env node
/**
 * Fetches the active PoE 2 softcore league economy from poe.ninja + poe2scout,
 * writes site/public/economy-snapshot.json matching vein_trade.EconomySnapshot,
 * and refreshes cached demo icons under site/public/icons/.
 */
import { writeFileSync, mkdirSync } from "node:fs";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const SITE_DIR = resolve(__dirname, "..");
const SNAPSHOT_PATH = resolve(SITE_DIR, "public/economy-snapshot.json");
const ICONS_DIR = resolve(SITE_DIR, "public/icons");

const POE_NINJA_BASE = "https://poe.ninja";
const POE2SCOUT_BASE = "https://api.poe2scout.com";
const POE_CDN_BASE = "https://web.poecdn.com";
const USER_AGENT = "vein-site-refresh/0.7 (+https://vein.luxus.ai)";

const POE_NINJA_CATEGORIES = [
  "Currency",
  "Fragments",
  "Abyss",
  "UncutGems",
  "LineageSupportGems",
  "Essences",
  "SoulCores",
  "Idols",
  "Runes",
  "Ritual",
  "Expedition",
  "Delirium",
  "Breach",
];

const POE2SCOUT_UNIQUE_CATEGORIES = [
  "armour",
  "weapon",
  "accessory",
  "flask",
  "jewel",
  "sanctum",
  "map",
];

const ALLOWED_ICON_HOSTS = new Set(["web.poecdn.com", "assets.poe.ninja"]);

const LOCAL_ICON_TARGETS = [
  { file: "exalted.webp", match: ["Exalted Orb"], fallbackUrl: "https://assets.poe.ninja/poe2/items/stackablecurrency/currencyaddmodtorare.webp" },
  { file: "divine.webp", match: ["Divine Orb"], fallbackUrl: "https://assets.poe.ninja/poe2/items/stackablecurrency/currencymodvalues.webp" },
  { file: "chaos.webp", match: ["Chaos Orb"], fallbackUrl: "https://assets.poe.ninja/poe2/items/stackablecurrency/currencyrerollrare.webp" },
  { file: "regal.png", match: ["Regal Orb"], fallbackUrl: null },
  { file: "alchemy.png", match: ["Orb of Alchemy"], fallbackUrl: null },
  { file: "vaal.png", match: ["Vaal Orb"], fallbackUrl: null },
  { file: "annul.png", match: ["Orb of Annulment"], fallbackUrl: null },
  { file: "artificer.webp", match: ["Artificer's Orb"], fallbackUrl: "https://assets.poe.ninja/poe2/items/stackablecurrency/currencyaddequipmentsocket.webp" },
  { file: "mirror.png", match: ["Mirror of Kalandra"], fallbackUrl: null },
  { file: "jeweller.webp", match: ["Perfect Jeweller's Orb", "Greater Jeweller's Orb"], fallbackUrl: "https://assets.poe.ninja/poe2/items/stackablecurrency/currencyrerollsocketnumbers03.webp" },
  { file: "fracturing.webp", match: ["Fracturing Orb"], fallbackUrl: "https://assets.poe.ninja/poe2/items/stackablecurrency/fracturingorb.webp" },
  { file: "essence-electricity.webp", match: ["Greater Essence of Electricity", "Essence of Electricity"], fallbackUrl: "https://assets.poe.ninja/poe2/items/stackablecurrency/greaterlightningessence.webp" },
  { file: "byrnabas.png", match: ["Byrnabas"], fallbackUrl: "https://web.poecdn.com/gen/image/WzI1LDE0LHsiZiI6IjJESXRlbXMvQmVsdHMvVW5pcXVlcy9CeXJuYWJhcyIsInciOjIsImgiOjEsInNjYWxlIjoxLCJyZWFsbSI6InBvZTIifV0/f4ee3256e9/Byrnabas.png" },
  { file: "astramentis.png", match: ["Astramentis"], fallbackUrl: "https://web.poecdn.com/gen/image/WzI1LDE0LHsiZiI6IjJESXRlbXMvQW11bGV0cy9VbmlxdWVzL0FzdHJhbWVudGlzIiwidyI6MSwiaCI6MSwic2NhbGUiOjEsInJlYWxtIjoicG9lMiJ9XQ/541d1c98f9/Astramentis.png" },
];

function roundNum(v) {
  if (!Number.isFinite(v) || v === 0) return 0;
  return Number(v.toPrecision(6));
}

function leagueSlug(league) {
  return league
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

function normalizeIconUrl(raw) {
  if (typeof raw !== "string") return undefined;
  const trimmed = raw.trim();
  if (!trimmed) return undefined;
  let candidate = "";
  if (trimmed.startsWith("/gen/image/")) {
    candidate = `${POE_CDN_BASE}${trimmed}`;
  } else if (trimmed.startsWith("/")) {
    candidate = `https://assets.poe.ninja${trimmed}`;
  } else if (trimmed.startsWith("https://")) {
    candidate = trimmed;
  } else {
    return undefined;
  }
  try {
    const u = new URL(candidate);
    if (u.protocol !== "https:" || !ALLOWED_ICON_HOSTS.has(u.hostname.toLowerCase())) {
      return undefined;
    }
    return u.toString();
  } catch {
    return undefined;
  }
}

function isValidImageMagic(buf) {
  if (!buf || buf.byteLength < 12) return false;
  const b = new Uint8Array(buf);
  const isPng = b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47;
  const isWebp =
    b[0] === 0x52 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x46 &&
    b[8] === 0x57 && b[9] === 0x45 && b[10] === 0x42 && b[11] === 0x50;
  return isPng || isWebp;
}

function expectedMimeMatches(file, buf) {
  const b = new Uint8Array(buf);
  if (file.endsWith(".png")) {
    return b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47;
  }
  if (file.endsWith(".webp")) {
    return (
      b[0] === 0x52 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x46 &&
      b[8] === 0x57 && b[9] === 0x45 && b[10] === 0x42 && b[11] === 0x50
    );
  }
  return false;
}

async function fetchJson(url, timeoutMs = 15000) {
  const ac = new AbortController();
  const timer = setTimeout(() => ac.abort(), timeoutMs);
  try {
    const res = await fetch(url, {
      headers: {
        "User-Agent": USER_AGENT,
        Accept: "application/json",
      },
      signal: ac.signal,
    });
    if (!res.ok) throw new Error(`HTTP ${res.status} for ${url}`);
    return await res.json();
  } finally {
    clearTimeout(timer);
  }
}

async function fetchBinary(url, timeoutMs = 12000) {
  const ac = new AbortController();
  const timer = setTimeout(() => ac.abort(), timeoutMs);
  try {
    const res = await fetch(url, {
      headers: {
        "User-Agent": USER_AGENT,
        Accept: "image/webp,image/png,image/*,*/*;q=0.8",
      },
      signal: ac.signal,
    });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    return await res.arrayBuffer();
  } finally {
    clearTimeout(timer);
  }
}

function ninjaRate(core, currency) {
  if (!core) return 0;
  if (typeof core.primary === "string" && core.primary.toLowerCase() === currency.toLowerCase()) {
    return 1;
  }
  const v = core.rates?.[currency];
  return typeof v === "number" && Number.isFinite(v) ? v : 0;
}

function parseNinjaOverview(dto, fallbackCategory, slug) {
  const core = dto?.core ?? {};
  const divRate = ninjaRate(core, "divine");
  const exRate = ninjaRate(core, "exalted");
  const chaosRate = ninjaRate(core, "chaos");
  const rates = {
    divine_to_exalted: divRate > 0 ? exRate / divRate : 0,
    divine_to_chaos: divRate > 0 ? chaosRate / divRate : 0,
  };

  const itemIndex = new Map();
  for (const item of dto?.items ?? []) {
    if (item && typeof item.id === "string") itemIndex.set(item.id, item);
  }

  const entries = [];
  for (const line of dto?.lines ?? []) {
    const pv = line?.primaryValue;
    if (typeof pv !== "number" || !Number.isFinite(pv) || pv <= 0) continue;
    const meta = itemIndex.get(line.id);
    const name = meta?.name || line.id;
    const category = meta?.category || fallbackCategory;
    const entry = {
      name,
      category,
      source: "PoeNinja",
      chaos_value: roundNum(pv * chaosRate),
      exalted_value: roundNum(pv * exRate),
      divine_value: roundNum(pv * divRate),
      sparkline: [],
    };
    if (Array.isArray(line?.sparkline?.data)) {
      const sp = line.sparkline.data
        .filter((v) => typeof v === "number" && Number.isFinite(v))
        .map(roundNum);
      if (sp.length > 0) entry.sparkline = sp;
      if (sp.length >= 2) entry.sparkline_days = 7;
    }
    if (typeof line?.sparkline?.totalChange === "number" && Number.isFinite(line.sparkline.totalChange)) {
      entry.change_pct = roundNum(line.sparkline.totalChange);
    }
    if (typeof line?.volumePrimaryValue === "number" && Number.isFinite(line.volumePrimaryValue)) {
      entry.volume = roundNum(line.volumePrimaryValue);
    }
    if (typeof core.primary === "string" && core.primary.length > 0) {
      entry.volume_currency = core.primary;
    }
    if (typeof meta?.detailsId === "string" && meta.detailsId.length > 0) {
      entry.details_url = `${POE_NINJA_BASE}/poe2/economy/${slug}/${meta.detailsId}`;
    }
    const iconUrl = normalizeIconUrl(meta?.image);
    if (iconUrl) entry.icon_url = iconUrl;
    entries.push(entry);
  }
  return { entries, rates };
}

function parseScoutUniques(dto, categorySlug, divineToExalted, divineToChaos) {
  const entries = [];
  for (const item of dto?.Items ?? []) {
    const exVal = item?.CurrentPrice;
    if (typeof exVal !== "number" || !Number.isFinite(exVal) || exVal <= 0) continue;
    const divVal = divineToExalted > 0 ? exVal / divineToExalted : 0;
    const chaosVal = divVal * divineToChaos;

    const newestFirst = [];
    for (const log of item?.PriceLogs ?? []) {
      if (newestFirst.length >= 7) break;
      const p = log?.Price;
      if (typeof p === "number" && Number.isFinite(p) && p > 0) {
        newestFirst.push(p);
      }
    }
    const sparkline = newestFirst.reverse().map(roundNum);
    const entry = {
      name: item.Name,
      category: `Unique ${categorySlug}`,
      source: "Poe2Scout",
      chaos_value: roundNum(chaosVal),
      exalted_value: roundNum(exVal),
      divine_value: roundNum(divVal),
      sparkline,
    };
    if (typeof item.Type === "string" && item.Type.trim().length > 0) {
      entry.base_type = item.Type.trim();
    }
    if (sparkline.length >= 2) {
      entry.sparkline_days = sparkline.length;
      if (sparkline[0] > 0) {
        entry.change_pct = roundNum(((sparkline[sparkline.length - 1] - sparkline[0]) / sparkline[0]) * 100);
      }
    }
    if (typeof item.CurrentQuantity === "number" && Number.isFinite(item.CurrentQuantity)) {
      entry.volume = roundNum(item.CurrentQuantity);
    }
    const iconUrl = normalizeIconUrl(item.IconUrl);
    if (iconUrl) entry.icon_url = iconUrl;
    entries.push(entry);
  }
  return entries;
}

async function main() {
  console.log("Fetching active PoE 2 league from poe2scout...");
  const leagues = await fetchJson(`${POE2SCOUT_BASE}/poe2/Leagues`);
  if (!Array.isArray(leagues) || leagues.length === 0) {
    throw new Error("poe2scout returned empty leagues list");
  }
  const active =
    leagues.find((l) => l.IsCurrent && !/hardcore|hc/i.test(l.Value || "")) ??
    leagues.find((l) => !/hardcore|hc|standard/i.test(l.Value || "")) ??
    leagues.find((l) => l.Value === "Standard") ??
    leagues[0];

  const leagueName = String(active.Value || "Standard").trim();
  const slug = leagueSlug(leagueName);
  let divineToExalted = typeof active.DivinePrice === "number" && active.DivinePrice > 0 ? active.DivinePrice : 0;
  let divineToChaos = typeof active.ChaosDivinePrice === "number" && active.ChaosDivinePrice > 0 ? active.ChaosDivinePrice : 0;
  console.log(`League: ${leagueName} (1 Div ≈ ${divineToExalted.toFixed(1)} Ex, ${divineToChaos.toFixed(1)} Chaos)`);

  const ninjaEntries = [];
  const seenNinja = new Set();
  for (const cat of POE_NINJA_CATEGORIES) {
    const url = `${POE_NINJA_BASE}/poe2/api/economy/exchange/current/overview?league=${encodeURIComponent(leagueName)}&type=${encodeURIComponent(cat)}`;
    try {
      const dto = await fetchJson(url);
      const { entries, rates } = parseNinjaOverview(dto, cat, slug);
      if (cat === "Currency" && rates.divine_to_exalted > 0) {
        if (divineToExalted <= 0) divineToExalted = rates.divine_to_exalted;
        if (divineToChaos <= 0) divineToChaos = rates.divine_to_chaos;
      }
      for (const e of entries) {
        const key = `${e.category.toLowerCase()}::${e.name.toLowerCase()}`;
        if (seenNinja.has(key)) continue;
        seenNinja.add(key);
        ninjaEntries.push(e);
      }
      console.log(`  poe.ninja ${cat}: ${entries.length}`);
    } catch (err) {
      console.warn(`  poe.ninja ${cat} skipped: ${err instanceof Error ? err.message : String(err)}`);
    }
  }

  const scoutEntries = [];
  const seenScout = new Set();
  for (const cat of POE2SCOUT_UNIQUE_CATEGORIES) {
    const url = `${POE2SCOUT_BASE}/poe2/Leagues/${encodeURIComponent(leagueName)}/Uniques/ByCategory?category=${encodeURIComponent(cat)}&page=1&perPage=250`;
    try {
      const dto = await fetchJson(url);
      const entries = parseScoutUniques(dto, cat, divineToExalted, divineToChaos);
      for (const e of entries) {
        const key = `${e.name.toLowerCase()}::${(e.base_type || "").toLowerCase()}`;
        if (seenScout.has(key)) continue;
        seenScout.add(key);
        scoutEntries.push(e);
      }
      console.log(`  poe2scout ${cat}: ${entries.length}`);
    } catch (err) {
      console.warn(`  poe2scout ${cat} skipped: ${err instanceof Error ? err.message : String(err)}`);
    }
  }

  const entries = [...ninjaEntries, ...scoutEntries];
  if (entries.length < 200) {
    throw new Error(`Too few economy entries fetched (${entries.length} < 200); aborting to keep previous snapshot.`);
  }

  const snapshot = {
    league: leagueName,
    updated_at_unix: Math.floor(Date.now() / 1000),
    divine_to_exalted: roundNum(divineToExalted),
    divine_to_chaos: roundNum(divineToChaos),
    ninja_count: ninjaEntries.length,
    scout_count: scoutEntries.length,
    entries,
  };

  mkdirSync(dirname(SNAPSHOT_PATH), { recursive: true });
  const json = JSON.stringify(snapshot);
  writeFileSync(SNAPSHOT_PATH, json);
  console.log(`Wrote ${SNAPSHOT_PATH}: ${entries.length} entries (${(json.length / 1024).toFixed(1)} KB)`);

  // Refresh the 14 local demo icons if matching URLs are reachable and have matching magic bytes.
  mkdirSync(ICONS_DIR, { recursive: true });
  let refreshedIcons = 0;
  for (const target of LOCAL_ICON_TARGETS) {
    let iconUrl = null;
    for (const name of target.match) {
      const found = entries.find((e) => e.name.toLowerCase() === name.toLowerCase() && e.icon_url);
      if (found?.icon_url) {
        iconUrl = found.icon_url;
        break;
      }
    }
    iconUrl = iconUrl || target.fallbackUrl;
    if (!iconUrl) continue;
    try {
      const buf = await fetchBinary(iconUrl);
      if (isValidImageMagic(buf) && expectedMimeMatches(target.file, buf)) {
        writeFileSync(resolve(ICONS_DIR, target.file), new Uint8Array(buf));
        refreshedIcons++;
      } else {
        console.warn(`  icon ${target.file}: skipped (magic bytes did not match extension)`);
      }
    } catch (err) {
      console.warn(`  icon ${target.file}: kept existing (${err instanceof Error ? err.message : String(err)})`);
    }
  }
  console.log(`Refreshed ${refreshedIcons}/${LOCAL_ICON_TARGETS.length} local demo icons.`);
}

main().catch((err) => {
  console.error("refresh-economy failed:", err);
  process.exit(1);
});
