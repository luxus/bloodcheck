import { mountFissureLine, attachButtonBloodDrip, type FissureController } from "./fx-canvas";
import type { ParsedItem, VeinWasmEngine } from "./wasm";

interface PresetItem {
  id: string;
  label: string;
  tag: string;
  clipboard: string;
  listings: Array<{ price: string; currency: string; age: string; seller: string; roll: string }>;
  scoutPrice: string;
  trend: string;
}

const PRESETS: PresetItem[] = [
  {
    id: "ghostwrithe",
    label: "Ghostwrithe",
    tag: "Unique",
    scoutPrice: "5.2 div",
    trend: "+12%",
    clipboard: `Item Class: Body Armours
Rarity: Unique
Ghostwrithe
Tattered Robe
--------
Quality: +20% (augmented)
Energy Shield: 154 (augmented)
--------
Requirements:
Level: 30
--------
Sockets: S S
--------
Item Level: 81
--------
+12 to Dexterity (rune)
18% increased Mana Regeneration Rate (rune)
--------
+100 to maximum Energy Shield
+33(29-37)% to Chaos Resistance
35% of Maximum Life Converted to Energy Shield`,
    listings: [
      { price: "4.8", currency: "div", age: "2m ago", seller: "VaalWeaver", roll: "+31% Chaos Res" },
      { price: "5.0", currency: "div", age: "7m ago", seller: "BloodScribe", roll: "+33% Chaos Res" },
      { price: "5.5", currency: "div", age: "11m ago", seller: "KalandraHex", roll: "+36% Chaos Res" },
      { price: "6.0", currency: "div", age: "19m ago", seller: "IronTide", roll: "+37% Chaos Res" },
    ],
  },
  {
    id: "ruby-ring",
    label: "Electrocuting Ruby Ring",
    tag: "Magic + Pseudo",
    scoutPrice: "85 ex",
    trend: "+6%",
    clipboard: `Item Class: Rings
Rarity: Magic
Electrocuting Ruby Ring of the Hearth
Ruby Ring
--------
Item Level: 81
--------
{ Implicit Modifier }
+23(20-30)% to Fire Resistance
--------
{ Prefix Modifier "Electrocuting" (Tier: 1) }
Adds 4(1-4) to 70(60-71) Lightning damage to Attacks
{ Suffix Modifier "of the Hearth" (Tier: 4) }
+28(26-30)% to Fire Resistance`,
    listings: [
      { price: "70", currency: "ex", age: "1m ago", seller: "SparkRunner", roll: "51% Ele Res" },
      { price: "85", currency: "ex", age: "5m ago", seller: "HearthCraft", roll: "53% Ele Res" },
      { price: "100", currency: "ex", age: "14m ago", seller: "StormForge", roll: "57% Ele Res" },
      { price: "1.1", currency: "div", age: "28m ago", seller: "ApexRings", roll: "59% Ele Res" },
    ],
  },
  {
    id: "breach-tablet",
    label: "Breach Tablet",
    tag: "Tablet",
    scoutPrice: "42 ex",
    trend: "+18%",
    clipboard: `Item Class: Tablet
Rarity: Magic
Challenger's Breach Tablet of the Hand
--------
Item Level: 79
--------
{ Implicit Modifier }
Adds an Otherworldly Breach to a Map
10 uses remaining
--------
{ Prefix Modifier "Challenger's" (Tier: 1) }
Monsters have 14(10-15)% increased Effectiveness
{ Suffix Modifier "of the Hand" (Tier: 1) }
13(5-20)% increased Effectiveness of Rare Breach Monsters in Map
--------
Can be used in a personal Map Device to add modifiers to a Map.`,
    listings: [
      { price: "35", currency: "ex", age: "3m ago", seller: "BreachLord", roll: "14% / 12%" },
      { price: "42", currency: "ex", age: "8m ago", seller: "MapJuicer", roll: "14% / 15%" },
      { price: "50", currency: "ex", age: "17m ago", seller: "RiftDelver", roll: "15% / 18%" },
      { price: "65", currency: "ex", age: "31m ago", seller: "AtlasKing", roll: "15% / 20%" },
    ],
  },
  {
    id: "brood-coat",
    label: "Brood Coat",
    tag: "Rare + Neg Mod",
    scoutPrice: "3.4 div",
    trend: "-4%",
    clipboard: `Item Class: Body Armours
Rarity: Rare
Brood Coat
Vile Robe
--------
Quality: +20% (augmented)
Energy Shield: 612 (augmented)
--------
Item Level: 82
--------
{ Prefix Modifier "Serrated" (Tier: 1) }
+142(130-150) to maximum Energy Shield
{ Prefix Modifier "Athlete's" (Tier: 2) }
+114(105-120) to maximum Life
{ Suffix Modifier "of the Magma" (Tier: 1) }
+43(41-45)% to Fire Resistance
{ Suffix Modifier "of the Penguin" (Tier: 2) }
+36(35-40)% to Cold Resistance
{ Suffix Modifier "of Weight" }
12% reduced Movement Speed`,
    listings: [
      { price: "2.9", currency: "div", age: "4m ago", seller: "RobeVendor", roll: "79% Ele Res" },
      { price: "3.4", currency: "div", age: "9m ago", seller: "HexBlade", roll: "82% Ele Res" },
      { price: "4.0", currency: "div", age: "22m ago", seller: "ESStacker", roll: "86% Ele Res" },
      { price: "4.5", currency: "div", age: "41m ago", seller: "CitadelGG", roll: "90% Ele Res" },
    ],
  },
  {
    id: "divine-orb",
    label: "Divine Orb",
    tag: "Currency",
    scoutPrice: "142 ex",
    trend: "+4.2%",
    clipboard: `Item Class: Stackable Currency
Rarity: Currency
Divine Orb
--------
Stack Size: 10/10
--------
Randomises the values of the random modifiers on an item
--------
Right click this item then left click a magic, rare or unique item to apply it.`,
    listings: [
      { price: "140", currency: "ex", age: "live", seller: "CurrencyEx", roll: "Bulk 50x" },
      { price: "142", currency: "ex", age: "live", seller: "WraeclastFX", roll: "Bulk 20x" },
      { price: "143", currency: "ex", age: "live", seller: "DivSwap", roll: "Bulk 100x" },
      { price: "145", currency: "ex", age: "live", seller: "ExaltBank", roll: "Instant" },
    ],
  },
];

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function rarityClass(rarity: string): string {
  const r = rarity.toLowerCase();
  if (r === "unique") return "rarity-unique";
  if (r === "rare") return "rarity-rare";
  if (r === "magic") return "rarity-magic";
  if (r === "currency") return "rarity-currency";
  return "rarity-normal";
}

function modBadgeClass(kind: string): string {
  const k = kind.toLowerCase();
  if (k === "psdo") return "badge-psdo";
  if (k === "imp") return "badge-imp";
  if (k === "rune") return "badge-rune";
  if (k === "pre") return "badge-pre";
  if (k === "suf") return "badge-suf";
  if (k === "frac") return "badge-frac";
  return "badge-exp";
}

export function mountPlayground(
  root: HTMLElement,
  wasm: VeinWasmEngine,
  getLiveDivineExalts: () => number | null,
): () => void {
  let activePreset = PRESETS[1]!;
  let pasteMode = false;
  let rawText = activePreset.clipboard;
  let parsed: ParsedItem | null = null;
  let parseMs = 0;
  let selectedMods = new Set<number>();
  let showJson = false;
  let searching = false;
  let showListings = false;
  let searchTimer = 0;
  let magicActive = false;

  const cleanups: Array<() => void> = [];
  let fissure: FissureController | null = null;

  const parseCurrent = () => {
    try {
      const res = wasm.parseItem(rawText);
      parsed = res.item;
      parseMs = res.parseMs;
      selectedMods = new Set();
      parsed.mods.forEach((m, idx) => {
        if (m.preselected) selectedMods.add(idx);
      });
      magicActive = parsed.rarity === "Magic";
    } catch {
      parsed = null;
    }
  };

  const buildActiveQuery = (): string => {
    if (!parsed) return "{}";
    const activeFilters = parsed.mods
      .map((m, idx) => ({ m, idx }))
      .filter(({ idx }) => selectedMods.has(idx))
      .map(({ m }) => ({
        kind: m.kind,
        text: m.text,
        value: m.value ? { min: Number(m.value) } : {},
      }));
    const queryObj = {
      ...parsed.trade_query,
      rarity_override: magicActive ? "magic" : parsed.rarity.toLowerCase(),
      stats: [{ type: "and", filters: activeFilters }],
    };
    return JSON.stringify(queryObj, null, 2);
  };

  const runSearch = () => {
    if (searching) return;
    searching = true;
    showListings = false;
    window.clearTimeout(searchTimer);
    fissure?.startSearching();
    updateSearchUi();
    searchTimer = window.setTimeout(() => {
      searching = false;
      showListings = true;
      fissure?.stopSearching();
      render();
    }, 1250);
  };

  const updateSearchUi = () => {
    const statusEl = root.querySelector<HTMLElement>("[data-search-status]");
    const searchBtn = root.querySelector<HTMLButtonElement>("[data-action='search']");
    if (statusEl) {
      statusEl.textContent = searching
        ? "Querying trade2 via Blood-WASM…"
        : `Parsed in ${parseMs.toFixed(2)} ms · ${selectedMods.size}/${parsed?.mods.length ?? 0} mods active`;
    }
    if (searchBtn) {
      searchBtn.disabled = searching;
    }
  };

  const render = () => {
    const oldDrips = cleanups.splice(0);
    for (const fn of oldDrips) fn();
    fissure?.destroy();
    fissure = null;

    const liveDiv = getLiveDivineExalts();
    const scoutLabel =
      activePreset.id === "divine-orb" && liveDiv !== null
        ? `${liveDiv} ex`
        : activePreset.scoutPrice;

    const modsHtml =
      parsed && parsed.mods.length > 0
        ? parsed.mods
            .map((m, idx) => {
              const checked = selectedMods.has(idx);
              const valClass = m.positive ? "mod-pos" : "mod-neg";
              return `
                <button type="button" class="mod-row ${checked ? "mod-checked" : ""} ${m.positive ? "" : "mod-is-neg"}" data-mod-idx="${idx}">
                  <span class="mod-check">${checked ? "+" : ""}</span>
                  <span class="mod-badge ${modBadgeClass(m.kind)}">${escapeHtml(m.kind)}</span>
                  ${m.tier ? `<span class="mod-tier">${escapeHtml(m.tier)}</span>` : ""}
                  <span class="mod-text ${valClass}">${escapeHtml(m.text)}</span>
                  <span class="mod-val">${m.fixed ? '<em class="mod-fixed">Fixed</em>' : m.value ? `<span class="val-pill">${escapeHtml(m.value)}</span>` : ""}</span>
                </button>`;
            })
            .join("")
        : `<div class="mod-empty">No explicit modifiers parsed (currency or empty clipboard).</div>`;

    const listingsHtml = showListings
      ? `
        <div class="listings-panel">
          <div class="listings-head">
            <span>Matching Trade2 Listings (preview)</span>
            <span class="listings-count">${activePreset.listings.length} online</span>
          </div>
          ${activePreset.listings
            .map(
              (l) => `
              <div class="listing-row">
                <span class="listing-price">${escapeHtml(l.price)} <span class="listing-cur">${escapeHtml(l.currency)}</span></span>
                <span class="listing-roll">${escapeHtml(l.roll)}</span>
                <span class="listing-seller">${escapeHtml(l.seller)}</span>
                <span class="listing-age">${escapeHtml(l.age)}</span>
              </div>`,
            )
            .join("")}
        </div>`
      : "";

    const defencesPills: string[] = [];
    if (parsed) {
      if (parsed.defences.armour > 0) defencesPills.push(`AR ${parsed.defences.armour}`);
      if (parsed.defences.evasion > 0) defencesPills.push(`EV ${parsed.defences.evasion}`);
      if (parsed.defences.energy_shield > 0) defencesPills.push(`ES ${parsed.defences.energy_shield}`);
      if (parsed.sockets > 0) defencesPills.push(`Sock ${parsed.sockets}`);
      if (parsed.quality > 0) defencesPills.push(`Q${parsed.quality}`);
      if (parsed.ilvl > 0) defencesPills.push(`ilvl ${parsed.ilvl}`);
      if (parsed.uses_remaining > 0) defencesPills.push(`${parsed.uses_remaining} uses`);
      if (parsed.stack_size) defencesPills.push(`Stack ${parsed.stack_size}`);
    }

    root.innerHTML = `
      <div class="pg-tabs" role="tablist" aria-label="Item presets">
        ${PRESETS.map(
          (p) => `
          <button
            type="button"
            role="tab"
            aria-selected="${!pasteMode && activePreset.id === p.id}"
            class="pg-tab ${!pasteMode && activePreset.id === p.id ? "is-active" : ""}"
            data-preset="${p.id}">
            <span>${escapeHtml(p.label)}</span>
            <small>${escapeHtml(p.tag)}</small>
          </button>`,
        ).join("")}
        <button
          type="button"
          role="tab"
          aria-selected="${pasteMode}"
          class="pg-tab pg-tab-paste ${pasteMode ? "is-active" : ""}"
          data-preset="__paste__">
          <span>Paste Item</span>
          <small>Ctrl+V</small>
        </button>
      </div>

      ${
        pasteMode
          ? `
          <div class="pg-paste-box">
            <label for="poe2-clip-input">Paste any PoE 2 <code>Ctrl+C</code> clipboard text (English, German, French, Spanish, Russian…):</label>
            <textarea id="poe2-clip-input" spellcheck="false" rows="6">${escapeHtml(rawText)}</textarea>
            <div class="pg-paste-actions">
              <button type="button" class="btn-vein btn-secondary" data-action="parse-clip">Parse with Blood-WASM</button>
              <span class="pg-latency">0 host imports · instant client-side parse</span>
            </div>
          </div>`
          : ""
      }

      <div class="overlay-shell">
        <div class="overlay-header">
          <div class="overlay-title-col">
            <div class="overlay-item-name ${parsed ? rarityClass(parsed.rarity) : ""}">
              ${escapeHtml(parsed?.name || "Unknown Item")}
            </div>
            <div class="overlay-item-sub">
              <span>${escapeHtml(parsed?.base_type || "")}</span>
              ${parsed?.item_class ? `<span class="sep">·</span><span>${escapeHtml(parsed.item_class)}</span>` : ""}
            </div>
          </div>
          <div class="overlay-header-right">
            <div class="econ-pill">
              <span class="econ-price">${escapeHtml(scoutLabel)}</span>
              <span class="econ-trend ${activePreset.trend.startsWith("-") ? "is-neg" : "is-pos"}">${escapeHtml(activePreset.trend)}</span>
            </div>
            <button type="button" class="icon-btn" data-action="refresh" title="Double-click for Refresh shockwave">
              <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                <path d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9"/>
                <path d="M13.5 2.5v3h-3"/>
              </svg>
            </button>
          </div>
        </div>

        <canvas class="fissure-canvas" aria-hidden="true"></canvas>

        <div class="overlay-chips">
          ${parsed?.base_type ? `<span class="chip chip-active">${escapeHtml(parsed.base_type)}</span>` : ""}
          <span class="chip ${parsed?.corrupted ? "chip-corrupted" : "chip-clean"}">${parsed?.corrupted ? "Corrupted" : "Uncorrupted"}</span>
          ${
            parsed?.can_toggle_magic
              ? `<button type="button" class="chip chip-toggle ${magicActive ? "chip-magic" : ""}" data-action="toggle-magic">Magic ${magicActive ? "ON" : "OFF"}</button>`
              : ""
          }
          ${defencesPills.map((d) => `<span class="chip chip-stat">${escapeHtml(d)}</span>`).join("")}
        </div>

        <div class="mods-section">
          <div class="mods-section-head">
            <span>Modifiers (${selectedMods.size}/${parsed?.mods.length ?? 0})</span>
            <button type="button" class="link-toggle" data-action="toggle-json">
              ${showJson ? "Hide trade2 JSON" : "Inspect trade2 JSON"}
            </button>
          </div>
          <div class="mods-list">${modsHtml}</div>
          ${showJson ? `<pre class="json-drawer">${escapeHtml(buildActiveQuery())}</pre>` : ""}
        </div>

        ${listingsHtml}

        <div class="overlay-footer">
          <div class="overlay-footer-btns">
            <button type="button" class="btn-vein btn-primary" data-action="search" ${searching ? "disabled" : ""}>
              <span>Search</span>
              <kbd>S</kbd>
            </button>
            <button type="button" class="btn-vein btn-secondary" data-action="refresh-click">
              <span>Refresh Burst</span>
            </button>
          </div>
          <div class="overlay-status" data-search-status>
            Parsed in ${parseMs.toFixed(2)} ms · ${selectedMods.size}/${parsed?.mods.length ?? 0} mods active
          </div>
        </div>
      </div>
    `;

    const fissCanvas = root.querySelector<HTMLCanvasElement>(".fissure-canvas");
    if (fissCanvas) {
      fissure = mountFissureLine(fissCanvas, wasm);
      if (searching) fissure.startSearching();
    }

    root.querySelectorAll<HTMLButtonElement>("[data-preset]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const id = btn.dataset.preset;
        if (id === "__paste__") {
          pasteMode = true;
        } else {
          const found = PRESETS.find((p) => p.id === id);
          if (found) {
            pasteMode = false;
            activePreset = found;
            rawText = found.clipboard;
            showListings = false;
            parseCurrent();
          }
        }
        render();
      });
    });

    root.querySelectorAll<HTMLButtonElement>("[data-mod-idx]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const idx = Number(btn.dataset.modIdx);
        if (selectedMods.has(idx)) selectedMods.delete(idx);
        else selectedMods.add(idx);
        render();
      });
    });

    root.querySelector("[data-action='toggle-magic']")?.addEventListener("click", () => {
      magicActive = !magicActive;
      render();
    });

    root.querySelector("[data-action='toggle-json']")?.addEventListener("click", () => {
      showJson = !showJson;
      render();
    });

    root.querySelector("[data-action='parse-clip']")?.addEventListener("click", () => {
      const ta = root.querySelector<HTMLTextAreaElement>("#poe2-clip-input");
      if (ta) {
        rawText = ta.value;
        showListings = false;
        parseCurrent();
        render();
      }
    });

    const searchBtn = root.querySelector<HTMLButtonElement>("[data-action='search']");
    if (searchBtn) {
      searchBtn.addEventListener("click", runSearch);
      cleanups.push(attachButtonBloodDrip(searchBtn, wasm, true));
    }

    const refreshBurstBtn = root.querySelector<HTMLButtonElement>("[data-action='refresh-click']");
    if (refreshBurstBtn) {
      refreshBurstBtn.addEventListener("click", () => fissure?.triggerRefreshBurst());
      cleanups.push(attachButtonBloodDrip(refreshBurstBtn, wasm, false));
    }

    const refreshIcon = root.querySelector<HTMLButtonElement>("[data-action='refresh']");
    refreshIcon?.addEventListener("dblclick", () => fissure?.triggerRefreshBurst());
    refreshIcon?.addEventListener("click", () => fissure?.triggerRefreshBurst());
  };

  parseCurrent();
  render();

  const onKeyDown = (e: KeyboardEvent) => {
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === "TEXTAREA" || tag === "INPUT") return;
    if (e.key.toLowerCase() === "s" && !e.metaKey && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      runSearch();
    }
  };
  document.addEventListener("keydown", onKeyDown);

  return () => {
    window.clearTimeout(searchTimer);
    document.removeEventListener("keydown", onKeyDown);
    fissure?.destroy();
    for (const fn of cleanups) fn();
  };
}
