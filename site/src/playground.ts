import { EV } from "./ui-web/abi.js";
import { renderer, type UiWebDrawFn } from "./ui-web/render.js";
import { openWindow, type UiWebFrame, type UiWebWindow, type WebActiveReport, type WebReportMod } from "./ui-web/window.js";

const REPORT_CATEGORIES = [
  "Wrong Base Type",
  "Wrong Rarity",
  "Wrong ilvl",
  "Wrong Granted Skill",
  "Missing / Wrong Pseudo",
  "Wrong Trade Query",
] as const;

type RowExpectation = "select" | "skip" | "hide" | "show" | "match" | "ignore";

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function modActualStateLabel(m: WebReportMod): string {
  if (!m.stat_id) return "[?] Unmatched";
  if (m.hidden) return "Hidden";
  if (m.mode === "Include") return "Selected";
  if (m.mode === "Exclude") return "Excluded";
  return "Off";
}

function expectationLabel(exp: RowExpectation): string {
  switch (exp) {
    case "select": return "Select";
    case "skip": return "Skip (Off)";
    case "hide": return "Hide";
    case "show": return "Show";
    case "match": return "Should match stat";
    case "ignore": return "Not a mod / ignore";
  }
}

function buildIssueMarkdown(
  report: WebActiveReport,
  selectedCategories: Set<string>,
  rowExpectations: Map<number, RowExpectation>,
  comment: string,
): { title: string; body: string } {
  const itemLabel = [report.name, report.base_type].filter(Boolean).join(" — ") || report.item_class || "PoE 2 Item";
  const title = `[Item report] ${itemLabel}`;
  const lines: string[] = [
    "### Item Summary (Vein actual)",
    `- **Item:** ${itemLabel}`,
    `- **Rarity / Class / ilvl:** ${report.rarity ?? "Unknown"} · ${report.category ?? report.item_class} · ilvl ${report.item_level ?? "?"}`,
    `- **Flags:** corrupted=\`${report.corrupted}\`, unmodifiable=\`${report.unmodifiable}\`${report.charm_slots != null ? `, charm_slots=\`${report.charm_slots}\`` : ""}`,
  ];
  if (report.granted_skills.length > 0) {
    lines.push(`- **Granted Skills (property):** ${report.granted_skills.map((s) => `\`${s}\``).join(", ")}`);
  }
  if (report.unparsed.length > 0) {
    lines.push(`- **Unparsed lines:** ${report.unparsed.map((s) => `\`${s}\``).join(", ")}`);
  }
  lines.push(`- **Parser DB:** \`vein-ui.wasm\` (${report.stats_templates} stat templates) · \`v0.8.1\``);

  if (selectedCategories.size > 0) {
    lines.push("", "### Issue Categories", ...Array.from(selectedCategories).map((c) => `- [x] ${c}`));
  }

  if (comment.trim()) {
    lines.push("", "### Comment", comment.trim());
  }

  lines.push("", "### Actual vs. Expected Modifiers", "| # | Badge | Actual | Expected | Modifier |", "|---|---|---|---|---|");
  for (const m of report.mods) {
    const exp = rowExpectations.get(m.idx);
    const actual = modActualStateLabel(m) + (m.min_text ? ` (min ${m.min_text})` : "");
    const expText = exp ? `**${expectationLabel(exp)}**` : "—";
    const modSafe = m.text.replace(/\|/g, "\\|").replace(/\n/g, " / ");
    const idNote = m.stat_id ? ` \`${m.stat_id}\`` : "";
    lines.push(`| ${m.idx + 1} | \`${m.badge}\` | ${actual} | ${expText} | ${modSafe}${idNote} |`);
  }

  lines.push("", "### Raw Item Clipboard", "```text", report.raw_text.trim(), "```");
  return { title, body: lines.join("\n") };
}

const LOGICAL_W = 920;
const LOGICAL_H = 560;
const IMAGE_EXTERNAL_BIT = 0x80000000 >>> 0;
const IMAGE_INST_STRIDE = 64;

function isAllowedExternalUrl(raw: string): boolean {
  try {
    const u = new URL(raw);
    if (u.protocol !== "https:") return false;
    const h = u.hostname.toLowerCase();
    return (
      h === "pathofexile.com" ||
      h.endsWith(".pathofexile.com") ||
      h === "poe.game.daum.net" ||
      h === "www.poe2wiki.net" ||
      h === "poe2db.tw" ||
      h === "www.craftofexile.com" ||
      h === "poe.ninja" ||
      h === "poe2scout.com" ||
      h === "github.com"
    );
  } catch {
    return false;
  }
}

interface WebIconSlotSpec {
  src: string;
  rounded?: boolean;
}

const WEB_ICON_SLOTS: Record<number, WebIconSlotSpec> = {
  1: { src: "/vein-logo.png", rounded: true },
  2: { src: "/icons/exalted.webp" },
  3: { src: "/icons/divine.webp" },
  4: { src: "/icons/chaos.webp" },
  5: { src: "/icons/regal.png" },
  6: { src: "/icons/alchemy.png" },
  7: { src: "/icons/vaal.png" },
  8: { src: "/icons/annul.png" },
  9: { src: "/icons/artificer.webp" },
  10: { src: "/icons/mirror.png" },
  11: { src: "/icons/byrnabas.png" },
  12: { src: "/icons/astramentis.png" },
  13: { src: "/icons/jeweller.webp" },
  14: { src: "/icons/fracturing.webp" },
  15: { src: "/icons/essence-electricity.webp" },
};

function paintWebImages(
  frame: UiWebFrame,
  scale: number,
  baseInk: CanvasRenderingContext2D | null,
  overlayInk: CanvasRenderingContext2D | null,
  loadedIcons: Map<number, { img: HTMLImageElement; rounded: boolean }>,
): void {
  if (!frame.imageCount || !frame.images || frame.images.byteLength < IMAGE_INST_STRIDE) return;
  const view = new DataView(
    frame.images.buffer,
    frame.images.byteOffset,
    Math.min(frame.images.byteLength, frame.imageCount * IMAGE_INST_STRIDE),
  );
  const count = Math.floor(view.byteLength / IMAGE_INST_STRIDE);
  for (let i = 0; i < count; i++) {
    const off = i * IMAGE_INST_STRIDE;
    const imageId = view.getUint32(off + 56, true);
    if ((imageId & IMAGE_EXTERNAL_BIT) === 0) continue;
    const slot = imageId & 0x7fffffff;
    const entry = loadedIcons.get(slot);
    if (!entry || !entry.img.complete || entry.img.naturalWidth <= 0 || entry.img.naturalHeight <= 0) continue;
    const flags = view.getUint32(off + 60, true);
    const ctx = (flags & 4) !== 0 ? overlayInk : baseInk;
    if (!ctx) continue;

    const x = view.getFloat32(off, true);
    const y = view.getFloat32(off + 4, true);
    const w = view.getFloat32(off + 8, true);
    const h = view.getFloat32(off + 12, true);
    if (w <= 0 || h <= 0) continue;

    const cx = view.getFloat32(off + 16, true);
    const cy = view.getFloat32(off + 20, true);
    const cw = view.getFloat32(off + 24, true);
    const ch = view.getFloat32(off + 28, true);

    ctx.save();
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    if (!(cx === 0 && cy === 0 && cw === 0 && ch === 0)) {
      if (cw <= 0 || ch <= 0) {
        ctx.restore();
        continue;
      }
      ctx.beginPath();
      ctx.rect(cx, cy, cw, ch);
      ctx.clip();
    }
    if (entry.rounded) {
      ctx.beginPath();
      ctx.roundRect(x, y, w, h, w * 0.21);
      ctx.clip();
      ctx.drawImage(entry.img, x, y, w, h);
    } else {
      const iw = entry.img.naturalWidth;
      const ih = entry.img.naturalHeight;
      const fit = Math.min(w / iw, h / ih);
      const dw = iw * fit;
      const dh = ih * fit;
      const dx = x + (w - dw) * 0.5;
      const dy = y + (h - dh) * 0.5;
      ctx.drawImage(entry.img, dx, dy, dw, dh);
    }
    ctx.restore();
  }
}

interface PresetBtn {
  id: number;
  label: string;
}

interface ScreenBtn {
  id: number;
  label: string;
}

const PRESETS: PresetBtn[] = [
  { id: 0, label: "Rare · Brood Coat" },
  { id: 1, label: "Unique · Byrnabas" },
  { id: 2, label: "Magic · Ruby Ring" },
  { id: 3, label: "Tablet · Breach" },
  { id: 4, label: "Currency · Artificer" },
];

const SCREENS: ScreenBtn[] = [
  { id: 0, label: "Price Check" },
  { id: 1, label: "Economy Search" },
  { id: 2, label: "Settings" },
  { id: 3, label: "Guide (4-Step)" },
];

const SAMPLE_PASTE = `Item Class: Rings
Rarity: Rare
Grim Coil
Ruby Ring
--------
Item Level: 82
--------
{ Implicit Modifier }
+26(20-30)% to Fire Resistance
--------
{ Prefix Modifier "Vigorous" (Tier: 1) }
+84(70-90) to maximum Life
{ Suffix Modifier "of the Tempest" (Tier: 1) }
+42(41-45)% to Lightning Resistance
{ Suffix Modifier "of the Magma" (Tier: 2) }
+38(36-40)% to Fire Resistance`;

function keyMods(e: KeyboardEvent | PointerEvent): number {
  let m = 0;
  if (e.shiftKey) m |= 1;
  if (e.ctrlKey) m |= 2;
  if (e.altKey) m |= 4;
  if (e.metaKey) m |= 8;
  return m;
}

function keyCodeFor(e: KeyboardEvent): number | null {
  switch (e.key) {
    case "ArrowUp": return 126;
    case "ArrowDown": return 125;
    case "ArrowLeft": return 123;
    case "ArrowRight": return 124;
    case "Enter": return 36;
    case "Escape": return 53;
    case "Tab": return 48;
    case "Backspace": return 51;
    case "Delete": return 117;
    case " ": return 49;
    default: return null;
  }
}

export async function mountPlayground(root: HTMLElement): Promise<() => void> {
  let activePreset = 0;
  let activeScreen = 0;
  let pasteOpen = false;
  let reportOpen = false;
  let disposed = false;
  let fullStatsLoaded = false;
  let anonConfigured: boolean | null = null;
  let anonSubmitting = false;
  let currentReport: WebActiveReport | null = null;
  const selectedCategories = new Set<string>();
  const rowExpectations = new Map<number, RowExpectation>();

  root.innerHTML = `
    <div class="vein-ui-shell">
      <div class="vein-ui-bar">
        <div class="vein-ui-group" data-presets>
          ${PRESETS.map(
            (p) =>
              `<button type="button" class="vein-ui-chip${p.id === activePreset ? " is-active" : ""}" data-preset="${p.id}">${p.label}</button>`,
          ).join("")}
        </div>
        <div class="vein-ui-bar-sep"></div>
        <div class="vein-ui-group" data-screens>
          ${SCREENS.map(
            (s) =>
              `<button type="button" class="vein-ui-chip${s.id === activeScreen ? " is-active" : ""}" data-screen="${s.id}">${s.label}</button>`,
          ).join("")}
          <button type="button" class="vein-ui-chip vein-ui-chip-paste" data-toggle-paste>Paste Item</button>
          <button type="button" class="vein-ui-chip vein-ui-chip-report" data-toggle-report>Something wrong?</button>
        </div>
      </div>

      <div class="vein-ui-paste" data-paste-panel hidden>
        <textarea data-paste-input spellcheck="false" placeholder="Paste any PoE 2 Ctrl+C item here…">${SAMPLE_PASTE}</textarea>
        <div class="vein-ui-paste-actions">
          <span class="vein-ui-paste-note" data-paste-note>Parsed live by Vein’s real item parser in WebAssembly</span>
          <button type="button" class="vein-ui-btn-parse" data-parse-submit>Parse Item</button>
        </div>
      </div>

      <div class="vein-ui-report" data-report-panel hidden>
        <input type="text" class="vein-ui-hp" data-report-hp name="website" tabindex="-1" autocomplete="off" aria-hidden="true">
        <div class="vein-ui-report-head">
          <div>
            <div class="vein-ui-report-kicker">Report unexpected parsing or preselect</div>
            <div class="vein-ui-report-title" data-report-item-title>Active Item</div>
            <div class="vein-ui-report-sub" data-report-item-meta></div>
          </div>
          <div class="vein-ui-report-head-actions">
            <span class="vein-ui-report-db" data-report-db-badge>Loading full stats DB…</span>
            <button type="button" class="vein-ui-chip vein-ui-chip-paste" data-report-paste-another>Paste another item</button>
          </div>
        </div>

        <div class="vein-ui-report-cats" data-report-cats>
          ${REPORT_CATEGORIES.map(
            (c) =>
              `<button type="button" class="vein-ui-chip vein-ui-report-cat" data-report-cat="${escapeHtml(c)}">${escapeHtml(c)}</button>`,
          ).join("")}
        </div>

        <div class="vein-ui-report-card">
          <div class="vein-ui-report-card-head">
            <span>2nd item view — click what you expected</span>
            <span data-report-diff-count>0 changes marked</span>
          </div>
          <div class="vein-ui-report-mods" data-report-mods></div>
        </div>

        <textarea class="vein-ui-report-comment" data-report-comment spellcheck="false" placeholder="Optional comment — e.g. what should be selected, matched, or ignored…"></textarea>

        <div class="vein-ui-report-actions">
          <span class="vein-ui-paste-note" data-report-status>No GitHub account needed — submits directly to luxus/vein issues.</span>
          <div class="vein-ui-group">
            <button type="button" class="vein-ui-chip" data-report-copy>Copy Markdown</button>
            <button type="button" class="vein-ui-chip" data-report-open-issue>Open with GitHub ↗</button>
            <button type="button" class="vein-ui-btn-parse" data-report-submit-anon>Submit Anonymously</button>
          </div>
        </div>
      </div>

      <div class="vein-ui-frame">
        <div class="vein-ui-surface" data-ui-surface tabindex="0" aria-label="Interactive Vein PoE 2 Price Checker running in WebAssembly">
          <canvas id="vein-ui-back"></canvas>
          <canvas id="vein-ui-labels" aria-hidden="true"></canvas>
          <canvas id="vein-ui-overlay" aria-hidden="true"></canvas>
          <canvas id="vein-ui-overlay-labels" aria-hidden="true"></canvas>
        </div>
      </div>

      <div class="vein-ui-meta">
        <span class="vein-ui-badge" data-ui-backend>Loading vein-ui.wasm…</span>
        <span>Web demo results · <strong>Open in Browser (B)</strong> opens live PoE 2 Trade</span>
        <a data-open-fallback target="_blank" rel="noopener noreferrer" hidden style="color:#ff8a96;font-weight:600;text-decoration:underline;">Open live link ↗</a>
      </div>
    </div>
  `;

  const surface = root.querySelector<HTMLElement>("[data-ui-surface]")!;
  const backCanvas = root.querySelector<HTMLCanvasElement>("#vein-ui-back")!;
  const labelsCanvas = root.querySelector<HTMLCanvasElement>("#vein-ui-labels")!;
  const overlayCanvas = root.querySelector<HTMLCanvasElement>("#vein-ui-overlay")!;
  const overlayLabelsCanvas = root.querySelector<HTMLCanvasElement>("#vein-ui-overlay-labels")!;
  const backendBadge = root.querySelector<HTMLElement>("[data-ui-backend]")!;
  const openFallback = root.querySelector<HTMLAnchorElement>("[data-open-fallback]")!;
  const pastePanel = root.querySelector<HTMLElement>("[data-paste-panel]")!;
  const pasteInput = root.querySelector<HTMLTextAreaElement>("[data-paste-input]")!;
  const pasteNote = root.querySelector<HTMLElement>("[data-paste-note]")!;
  const reportPanel = root.querySelector<HTMLElement>("[data-report-panel]")!;
  const reportTitle = root.querySelector<HTMLElement>("[data-report-item-title]")!;
  const reportMeta = root.querySelector<HTMLElement>("[data-report-item-meta]")!;
  const reportDbBadge = root.querySelector<HTMLElement>("[data-report-db-badge]")!;
  const reportDiffCount = root.querySelector<HTMLElement>("[data-report-diff-count]")!;
  const reportMods = root.querySelector<HTMLElement>("[data-report-mods]")!;
  const reportComment = root.querySelector<HTMLTextAreaElement>("[data-report-comment]")!;
  const reportHp = root.querySelector<HTMLInputElement>("[data-report-hp]")!;
  const reportStatus = root.querySelector<HTMLElement>("[data-report-status]")!;
  const submitAnonBtn = root.querySelector<HTMLButtonElement>("[data-report-submit-anon]")!;
  const toggleReportBtn = root.querySelector<HTMLButtonElement>("[data-toggle-report]");

  const resetAnonSubmitState = () => {
    submitAnonBtn.disabled = anonSubmitting || anonConfigured === false;
    if (!anonSubmitting) {
      submitAnonBtn.textContent = "Submit Anonymously";
    }
  };

  const checkReportStatus = () => {
    void fetch("/api/report/status", { cache: "no-store" })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`HTTP ${r.status}`))))
      .then((raw: unknown) => {
        if (disposed) return;
        const data = (raw && typeof raw === "object" ? raw : {}) as { configured?: unknown };
        anonConfigured = Boolean(data.configured);
        if (!anonConfigured) {
          submitAnonBtn.disabled = true;
          submitAnonBtn.title = "Anonymous submit is waiting for server setup.";
          reportStatus.textContent =
            "Anonymous submit is waiting for server setup — use Open with GitHub ↗ or Copy Markdown.";
        } else {
          submitAnonBtn.disabled = anonSubmitting;
          submitAnonBtn.title = "";
          if (!submitAnonBtn.textContent?.includes("Submitted")) {
            reportStatus.textContent =
              "No GitHub account needed — submits directly to luxus/vein issues.";
          }
        }
      })
      .catch(() => {
        if (disposed) return;
        anonConfigured = null;
        resetAnonSubmitState();
      });
  };

  const updateReportDiffCount = () => {
    const parts: string[] = [];
    if (rowExpectations.size > 0) parts.push(`${rowExpectations.size} mod${rowExpectations.size === 1 ? "" : "s"} marked`);
    if (selectedCategories.size > 0) parts.push(`${selectedCategories.size} categor${selectedCategories.size === 1 ? "y" : "ies"}`);
    reportDiffCount.textContent = parts.length > 0 ? parts.join(" · ") : "0 changes marked";
  };

  const renderReportMods = () => {
    if (!currentReport) {
      reportMods.innerHTML = `<div class="vein-ui-report-empty">No active item loaded yet.</div>`;
      updateReportDiffCount();
      return;
    }
    const titleParts = [currentReport.name, currentReport.base_type].filter(Boolean);
    reportTitle.textContent = titleParts.join(" — ") || currentReport.item_class || "Active Item";
    const metaParts: string[] = [
      currentReport.rarity ?? "Unknown",
      currentReport.category ?? currentReport.item_class,
      `ilvl ${currentReport.item_level ?? "?"}`,
    ];
    if (currentReport.granted_skills.length > 0) {
      metaParts.push(`Skill: ${currentReport.granted_skills.join(", ")}`);
    }
    if (currentReport.unparsed.length > 0) {
      metaParts.push(`${currentReport.unparsed.length} unparsed`);
    }
    reportMeta.textContent = metaParts.join(" · ");
    reportDbBadge.textContent = fullStatsLoaded
      ? `Full DB · ${currentReport.stats_templates.toLocaleString()} stats`
      : `Demo DB · ${currentReport.stats_templates.toLocaleString()} stats`;
    reportDbBadge.classList.toggle("is-full", fullStatsLoaded);

    if (currentReport.mods.length === 0) {
      reportMods.innerHTML = `<div class="vein-ui-report-empty">No modifiers parsed for this item. Use the category chips or comment below if modifiers were missed.</div>`;
      updateReportDiffCount();
      return;
    }

    reportMods.innerHTML = currentReport.mods
      .map((m) => {
        const exp = rowExpectations.get(m.idx);
        const stateClass = !m.stat_id
          ? "is-unmatched"
          : m.hidden
            ? "is-hidden"
            : m.mode === "Include"
              ? "is-selected"
              : "is-off";
        const buttons: Array<{ action: RowExpectation; label: string }> = !m.stat_id
          ? [
              { action: "match", label: "Should match stat" },
              { action: "ignore", label: "Not a mod / ignore" },
            ]
          : [
              m.mode === "Include"
                ? { action: "skip", label: "✕ Skip" }
                : { action: "select", label: "✓ Select" },
              m.hidden
                ? { action: "show", label: "Show" }
                : { action: "hide", label: "Hide" },
            ];
        return `
          <div class="vein-ui-report-row ${stateClass}${exp ? " has-exp" : ""}">
            <span class="vein-ui-report-badge">${escapeHtml(m.badge)}</span>
            <span class="vein-ui-report-state">${escapeHtml(modActualStateLabel(m))}</span>
            <span class="vein-ui-report-text">${escapeHtml(m.text)}${m.min_text ? ` <em>(min ${escapeHtml(m.min_text)})</em>` : ""}</span>
            <span class="vein-ui-report-btns">
              ${buttons
                .map(
                  (b) =>
                    `<button type="button" class="vein-ui-exp-btn${exp === b.action ? " is-active" : ""}" data-exp-idx="${m.idx}" data-exp-action="${b.action}">${b.label}</button>`,
                )
                .join("")}
            </span>
          </div>
        `;
      })
      .join("");
    updateReportDiffCount();
  };

  const refreshReport = (resetExpectations = false) => {
    if (!win || win.dead) return;
    currentReport = win.readActiveReport();
    if (resetExpectations) {
      rowExpectations.clear();
      resetAnonSubmitState();
    }
    renderReportMods();
  };

  const updateActiveChips = () => {
    root.querySelectorAll<HTMLButtonElement>("[data-preset]").forEach((btn) => {
      btn.classList.toggle("is-active", activeScreen === 0 && Number(btn.dataset.preset) === activePreset);
    });
    root.querySelectorAll<HTMLButtonElement>("[data-screen]").forEach((btn) => {
      btn.classList.toggle("is-active", Number(btn.dataset.screen) === activeScreen);
    });
  };

  let drawFn: UiWebDrawFn | null = null;
  let destroyRenderer: (() => void) | null = null;
  let win: UiWebWindow | null = null;
  let raf = 0;
  let timer = 0;
  let toastClearTimer = 0;
  let iconPaintRaf = 0;
  let lastFrame: UiWebFrame | null = null;
  const loadedIcons = new Map<number, { img: HTMLImageElement; rounded: boolean }>();
  const dynamicIconUrls = new Map<number, string>();
  const scheduleIconRepaint = () => {
    if (disposed || iconPaintRaf || !lastFrame || !drawFn) return;
    iconPaintRaf = requestAnimationFrame(() => {
      iconPaintRaf = 0;
      if (disposed || !lastFrame) return;
      const scale = getScale();
      const baseInk = (surface.querySelector("#vein-ui-labels") as HTMLCanvasElement | null)?.getContext("2d") ?? null;
      const overlayInk = (surface.querySelector("#vein-ui-overlay-labels") as HTMLCanvasElement | null)?.getContext("2d") ?? null;
      paintWebImages(lastFrame, scale, baseInk, overlayInk, loadedIcons);
    });
  };
  const isAllowedIconUrl = (url: string) =>
    url.startsWith("https://web.poecdn.com/") || url.startsWith("https://assets.poe.ninja/");
  const syncDynamicIcons = () => {
    if (disposed || !win || win.dead) return;
    const slots = win.readIconSlots();
    const keep = new Set<number>();
    let changed = false;
    for (const { slot, url } of slots) {
      if (!isAllowedIconUrl(url)) continue;
      keep.add(slot);
      if (dynamicIconUrls.get(slot) === url) continue;
      dynamicIconUrls.set(slot, url);
      const img = new Image();
      img.decoding = "async";
      img.referrerPolicy = "no-referrer";
      img.onload = scheduleIconRepaint;
      img.src = url;
      loadedIcons.set(slot, { img, rounded: false });
      changed = true;
    }
    for (const slot of Array.from(dynamicIconUrls.keys())) {
      if (!keep.has(slot)) {
        dynamicIconUrls.delete(slot);
        loadedIcons.delete(slot);
        changed = true;
      }
    }
    if (changed) scheduleIconRepaint();
  };
  for (const [slotStr, spec] of Object.entries(WEB_ICON_SLOTS)) {
    const slot = Number(slotStr);
    const img = new Image();
    img.src = spec.src;
    img.onload = scheduleIconRepaint;
    loadedIcons.set(slot, { img, rounded: Boolean(spec.rounded) });
  }

  const getScale = () => Math.min(Math.max(window.devicePixelRatio || 1, 1), 2.5);
  const sizeCanvases = () => {
    const scale = getScale();
    const cw = Math.round(LOGICAL_W * scale);
    const ch = Math.round(LOGICAL_H * scale);
    for (const c of surface.querySelectorAll("canvas")) {
      c.width = cw;
      c.height = ch;
    }
    return scale;
  };

  const fail = (err: unknown) => {
    backendBadge.textContent = `UI error: ${err instanceof Error ? err.message : String(err)}`;
  };

  const clearSched = () => {
    if (raf) {
      cancelAnimationFrame(raf);
      raf = 0;
    }
    if (timer) {
      window.clearTimeout(timer);
      timer = 0;
    }
  };

  const step = (kind = 0, mods = 0, a = 0, b = 0) => {
    if (disposed || !win || win.dead || !drawFn) return;
    try {
      const frame = win.step(performance.now(), kind, mods, a, b);
      lastFrame = frame;
      const openUrl = win.takeOpenUrl();
      if (openUrl && isAllowedExternalUrl(openUrl)) {
        const opened = window.open(openUrl, "_blank", "noopener,noreferrer");
        if (!opened) {
          openFallback.href = openUrl;
          openFallback.textContent = "Popup blocked — open live link ↗";
          openFallback.hidden = false;
        } else {
          openFallback.hidden = true;
        }
      }
      if (kind === EV.up || kind === EV.key || kind === EV.text) {
        if (toastClearTimer) {
          window.clearTimeout(toastClearTimer);
          toastClearTimer = 0;
        }
        toastClearTimer = window.setTimeout(() => {
          toastClearTimer = 0;
          step(0, 0, 0, 0);
        }, 5200);
      }
      const scale = getScale();
      const baseInk = (surface.querySelector("#vein-ui-labels") as HTMLCanvasElement | null)?.getContext("2d") ?? null;
      const overlayInk = (surface.querySelector("#vein-ui-overlay-labels") as HTMLCanvasElement | null)?.getContext("2d") ?? null;
      drawFn(frame, LOGICAL_W, LOGICAL_H, scale, {
        baseInk,
        overlayInk,
        showShapes: true,
        showLabels: true,
      });
      if (activeScreen === 1) syncDynamicIcons();
      paintWebImages(frame, scale, baseInk, overlayInk, loadedIcons);
      clearSched();
      if (frame.wakeup.kind === "now") {
        raf = requestAnimationFrame(() => {
          raf = 0;
          step();
        });
      } else if (frame.wakeup.kind === "at" && typeof frame.wakeup.deadline === "number") {
        const waitMs = Math.max(0, Math.min(2_147_483_647, Math.ceil(frame.wakeup.deadline - performance.now())));
        timer = window.setTimeout(() => {
          timer = 0;
          step();
        }, waitMs);
      }
    } catch (err) {
      fail(err);
    }
  };

  const readPoint = (e: PointerEvent | WheelEvent): [number, number] | null => {
    const box = surface.getBoundingClientRect();
    if (!box.width || !box.height) return null;
    const x = Math.round((16 * (e.clientX - box.left) * LOGICAL_W) / box.width);
    const y = Math.round((16 * (e.clientY - box.top) * LOGICAL_H) / box.height);
    return Number.isFinite(x) && Number.isFinite(y) ? [x, y] : null;
  };

  try {
    const [backendName, nextDraw, nextDestroy] = await renderer(backCanvas, fail, overlayCanvas);
    if (disposed) {
      nextDestroy();
      return () => {};
    }
    drawFn = nextDraw;
    destroyRenderer = nextDestroy;
    sizeCanvases();

    const resp = await fetch(`/vein-ui.wasm?v=${__VEIN_UI_HASH__}`);
    if (!resp.ok) throw new Error(`HTTP ${resp.status} loading vein-ui.wasm`);
    const bytes = await resp.arrayBuffer();
    if (disposed) return () => {};

    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    win = await openWindow(bytes, LOGICAL_W, LOGICAL_H, reduced);
    if (disposed) {
      win.close();
      return () => {};
    }
    backendBadge.textContent = `vein-ui.wasm · ${(bytes.byteLength / (1024 * 1024)).toFixed(1)} MB · ${backendName}`;
    step(0, 0, 0, 0);
    void fetch(`/economy-snapshot.json?v=${__VEIN_ECON_HASH__}`)
      .then((r) => (r.ok ? r.text() : Promise.reject(new Error(`HTTP ${r.status}`))))
      .then((jsonText) => {
        if (disposed || !win || win.dead) return;
        if (win.loadEconomyJson(jsonText)) {
          syncDynamicIcons();
          if (activeScreen === 1) step(0, 0, 0, 0);
        }
      })
      .catch((err) => {
        console.warn("Economy snapshot fetch skipped:", err);
      });

    void Promise.all([
      fetch(`/data/trade2_stats.json?v=${__VEIN_STATS_HASH__}`).then((r) => (r.ok ? r.text() : Promise.reject(new Error(`HTTP ${r.status}`)))),
      fetch(`/data/stat_aliases.json?v=${__VEIN_STATS_HASH__}`).then((r) => (r.ok ? r.text() : Promise.reject(new Error(`HTTP ${r.status}`)))),
      fetch(`/data/lower_better_stats.json?v=${__VEIN_STATS_HASH__}`).then((r) => (r.ok ? r.text() : "[]")),
    ])
      .then(([statsJson, aliasesJson, lbJson]) => {
        if (disposed || !win || win.dead) return;
        if (win.loadStatsDb(statsJson, aliasesJson, lbJson)) {
          fullStatsLoaded = true;
          step(0, 0, 0, 0);
          refreshReport(false);
        }
      })
      .catch((err) => {
        console.warn("Full stats DB fetch skipped:", err);
        reportDbBadge.textContent = "Demo DB (full DB unavailable)";
      });
  } catch (err) {
    fail(err);
    return () => {};
  }

  // Keep references clean if renderer replaced canvas nodes for Canvas 2D fallback.
  void labelsCanvas;
  void overlayLabelsCanvas;

  const onPointerMove = (e: PointerEvent) => {
    const pt = readPoint(e);
    if (pt) step(EV.move, keyMods(e), pt[0], pt[1]);
  };
  const onPointerDown = (e: PointerEvent) => {
    surface.focus({ preventScroll: true });
    const pt = readPoint(e);
    if (pt) step(EV.down, keyMods(e), pt[0], pt[1]);
  };
  const onPointerUp = (e: PointerEvent) => {
    const pt = readPoint(e);
    if (pt) step(EV.up, keyMods(e), pt[0], pt[1]);
  };
  const onWheel = (e: WheelEvent) => {
    const pt = readPoint(e);
    if (!pt) return;
    e.preventDefault();
    step(EV.move, 0, pt[0], pt[1]);
    step(EV.scroll, 0, Math.round(e.deltaX * 16), Math.round(e.deltaY * 16));
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const code = keyCodeFor(e);
    if (code !== null) {
      if (e.key.startsWith("Arrow") || e.key === " ") e.preventDefault();
      step(EV.key, keyMods(e), code, 0);
      return;
    }
    if (e.key.length === 1 && !e.ctrlKey && !e.metaKey) {
      step(EV.text, keyMods(e), 0, e.key.charCodeAt(0));
    } else if (e.key.length === 1) {
      step(EV.key, keyMods(e), e.key.toLowerCase().charCodeAt(0), 0);
    }
  };
  const onResize = () => {
    sizeCanvases();
    if (lastFrame) {
      step(EV.resize, 0, Math.round(LOGICAL_W * 16), Math.round(LOGICAL_H * 16));
    }
  };

  surface.addEventListener("pointermove", onPointerMove);
  surface.addEventListener("pointerdown", onPointerDown);
  surface.addEventListener("pointerup", onPointerUp);
  surface.addEventListener("wheel", onWheel, { passive: false });
  surface.addEventListener("keydown", onKeyDown);
  window.addEventListener("resize", onResize);

  root.querySelectorAll<HTMLButtonElement>("[data-preset]").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (!win) return;
      activePreset = Number(btn.dataset.preset);
      activeScreen = 0;
      win.loadPreset(activePreset);
      updateActiveChips();
      step();
      refreshReport(true);
    });
  });

  root.querySelectorAll<HTMLButtonElement>("[data-screen]").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (!win) return;
      activeScreen = Number(btn.dataset.screen);
      win.setScreen(activeScreen);
      updateActiveChips();
      step();
      if (activeScreen === 1) {
        syncDynamicIcons();
        const searchCtrl = lastFrame?.controls.find((c) => c.role === 8);
        if (searchCtrl && searchCtrl.rect.length >= 4 && searchCtrl.rect[2] > 0 && searchCtrl.rect[3] > 0) {
          const cx = Math.round((searchCtrl.rect[0] + searchCtrl.rect[2] * 0.5) * 16);
          const cy = Math.round((searchCtrl.rect[1] + searchCtrl.rect[3] * 0.5) * 16);
          surface.focus({ preventScroll: true });
          step(EV.down, 0, cx, cy);
          step(EV.up, 0, cx, cy);
        }
      }
    });
  });

  const togglePasteBtn = root.querySelector<HTMLButtonElement>("[data-toggle-paste]");
  const parseSubmitBtn = root.querySelector<HTMLButtonElement>("[data-parse-submit]");
  togglePasteBtn?.addEventListener("click", () => {
    pasteOpen = !pasteOpen;
    pastePanel.hidden = !pasteOpen;
    togglePasteBtn.classList.toggle("is-active", pasteOpen);
    if (pasteOpen) {
      pasteInput.focus();
      pasteInput.select();
    }
  });

  pasteInput.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      parseSubmitBtn?.click();
    }
  });

  parseSubmitBtn?.addEventListener("click", () => {
    if (!win) return;
    const raw = pasteInput.value.trim();
    if (!raw) {
      pasteNote.textContent = "Paste a PoE 2 Ctrl+C item first.";
      return;
    }
    const ok = win.parseText(raw);
    if (ok) {
      activeScreen = 0;
      updateActiveChips();
      pasteNote.textContent = "Parsed live in Vein!";
      pasteOpen = false;
      pastePanel.hidden = true;
      togglePasteBtn?.classList.remove("is-active");
      step();
      refreshReport(true);
    } else {
      pasteNote.textContent = "Could not parse item — make sure it starts with Item Class: / Rarity:.";
    }
  });

  toggleReportBtn?.addEventListener("click", () => {
    reportOpen = !reportOpen;
    reportPanel.hidden = !reportOpen;
    toggleReportBtn.classList.toggle("is-active", reportOpen);
    if (reportOpen) {
      refreshReport(false);
      checkReportStatus();
    }
  });

  root.querySelector<HTMLButtonElement>("[data-report-paste-another]")?.addEventListener("click", () => {
    pasteOpen = true;
    pastePanel.hidden = false;
    togglePasteBtn?.classList.add("is-active");
    pasteInput.focus();
    pasteInput.select();
  });

  root.querySelectorAll<HTMLButtonElement>("[data-report-cat]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const cat = btn.dataset.reportCat || "";
      if (!cat) return;
      if (selectedCategories.has(cat)) {
        selectedCategories.delete(cat);
        btn.classList.remove("is-active");
      } else {
        selectedCategories.add(cat);
        btn.classList.add("is-active");
      }
      updateReportDiffCount();
      resetAnonSubmitState();
    });
  });

  reportComment.addEventListener("input", () => {
    resetAnonSubmitState();
  });

  reportMods.addEventListener("click", (e) => {
    const target = (e.target as HTMLElement | null)?.closest<HTMLButtonElement>("[data-exp-idx]");
    if (!target) return;
    const idx = Number(target.dataset.expIdx);
    const action = target.dataset.expAction as RowExpectation | undefined;
    if (!Number.isInteger(idx) || !action) return;
    if (rowExpectations.get(idx) === action) {
      rowExpectations.delete(idx);
    } else {
      rowExpectations.set(idx, action);
    }
    renderReportMods();
    resetAnonSubmitState();
  });

  const copyMarkdown = async (text: string): Promise<boolean> => {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      return false;
    }
  };

  root.querySelector<HTMLButtonElement>("[data-report-copy]")?.addEventListener("click", () => {
    if (!currentReport) return;
    const { body } = buildIssueMarkdown(currentReport, selectedCategories, rowExpectations, reportComment.value);
    void copyMarkdown(body).then((ok) => {
      reportStatus.textContent = ok
        ? "Copied Markdown report to clipboard."
        : "Clipboard blocked — select text manually.";
    });
  });

  root.querySelector<HTMLButtonElement>("[data-report-open-issue]")?.addEventListener("click", () => {
    if (!currentReport) return;
    const { title, body } = buildIssueMarkdown(currentReport, selectedCategories, rowExpectations, reportComment.value);
    const fullUrl =
      `https://github.com/luxus/vein/issues/new?labels=bug&title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`;
    if (fullUrl.length <= 7000) {
      window.open(fullUrl, "_blank", "noopener,noreferrer");
      reportStatus.textContent = "Opened prefilled GitHub issue draft in a new tab.";
      return;
    }
    void copyMarkdown(body).then((ok) => {
      const shortBody = ok
        ? "Full item report copied to clipboard — press Ctrl+V here."
        : "Item report was too long for URL — please use Copy Markdown and paste it here.";
      const shortUrl =
        `https://github.com/luxus/vein/issues/new?labels=bug&title=${encodeURIComponent(title)}&body=${encodeURIComponent(shortBody)}`;
      window.open(shortUrl, "_blank", "noopener,noreferrer");
      reportStatus.textContent = ok
        ? "Report exceeded URL limit — full Markdown copied to clipboard, press Ctrl+V in GitHub."
        : "Report exceeded URL limit — click Copy Markdown and paste it in GitHub.";
    });
  });

  submitAnonBtn.addEventListener("click", () => {
    if (!currentReport || anonSubmitting) return;
    const { title, body } = buildIssueMarkdown(
      currentReport,
      selectedCategories,
      rowExpectations,
      reportComment.value,
    );
    anonSubmitting = true;
    submitAnonBtn.disabled = true;
    submitAnonBtn.textContent = "Submitting…";
    reportStatus.textContent = "Submitting anonymous report…";

    void fetch("/api/report", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        title,
        body,
        raw_text: currentReport.raw_text,
        website: reportHp.value,
      }),
    })
      .then(async (res) => {
        let data: { ok?: unknown; duplicate?: unknown; number?: unknown; url?: unknown } = {};
        try {
          data = (await res.json()) as typeof data;
        } catch {
          data = {};
        }
        if (disposed) return;

        if (
          res.ok &&
          data.ok === true &&
          typeof data.number === "number" &&
          typeof data.url === "string" &&
          data.url.startsWith("https://github.com/luxus/vein/issues/")
        ) {
          const prefix = data.duplicate === true ? "Already reported — " : "Submitted! ";
          const link = document.createElement("a");
          link.className = "vein-ui-report-link";
          link.href = data.url;
          link.target = "_blank";
          link.rel = "noopener noreferrer";
          link.textContent = `Issue #${data.number} ↗`;
          reportStatus.replaceChildren(document.createTextNode(prefix), link);
          submitAnonBtn.textContent = "Submitted ✓";
          submitAnonBtn.disabled = false;
          return;
        }

        if (res.status === 429) {
          reportStatus.textContent =
            "Rate limit reached — please wait a few minutes or use Open with GitHub ↗.";
          return;
        }
        if (res.status === 503) {
          anonConfigured = false;
          submitAnonBtn.disabled = true;
          submitAnonBtn.title = "Anonymous submit is waiting for server setup.";
          reportStatus.textContent =
            "Anonymous submit isn't configured yet — use Open with GitHub ↗ or Copy Markdown.";
          return;
        }
        reportStatus.textContent =
          "Could not submit automatically — use Open with GitHub ↗ or Copy Markdown.";
      })
      .catch(() => {
        if (disposed) return;
        reportStatus.textContent =
          "Could not submit automatically — use Open with GitHub ↗ or Copy Markdown.";
      })
      .finally(() => {
        anonSubmitting = false;
        if (disposed) return;
        if (submitAnonBtn.textContent === "Submitting…") {
          submitAnonBtn.textContent = "Submit Anonymously";
          submitAnonBtn.disabled = anonConfigured === false;
        }
      });
  });

  return () => {
    disposed = true;
    clearSched();
    if (toastClearTimer) {
      window.clearTimeout(toastClearTimer);
      toastClearTimer = 0;
    }
    if (iconPaintRaf) {
      cancelAnimationFrame(iconPaintRaf);
      iconPaintRaf = 0;
    }
    surface.removeEventListener("pointermove", onPointerMove);
    surface.removeEventListener("pointerdown", onPointerDown);
    surface.removeEventListener("pointerup", onPointerUp);
    surface.removeEventListener("wheel", onWheel);
    surface.removeEventListener("keydown", onKeyDown);
    window.removeEventListener("resize", onResize);
    for (const entry of loadedIcons.values()) {
      entry.img.onload = null;
    }
    try {
      destroyRenderer?.();
    } catch {}
    try {
      win?.close();
    } catch {}
  };
}
