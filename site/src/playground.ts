import { EV } from "./ui-web/abi.js";
import { renderer, type UiWebDrawFn } from "./ui-web/render.js";
import { openWindow, type UiWebFrame, type UiWebWindow } from "./ui-web/window.js";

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
  let disposed = false;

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
        </div>
      </div>

      <div class="vein-ui-paste" data-paste-panel hidden>
        <textarea data-paste-input spellcheck="false" placeholder="Paste any PoE 2 Ctrl+C item here…">${SAMPLE_PASTE}</textarea>
        <div class="vein-ui-paste-actions">
          <span class="vein-ui-paste-note" data-paste-note>Parsed live by Vein’s real item parser in WebAssembly</span>
          <button type="button" class="vein-ui-btn-parse" data-parse-submit>Parse Item</button>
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
    } else {
      pasteNote.textContent = "Could not parse item — make sure it starts with Item Class: / Rarity:.";
    }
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
    try {
      destroyRenderer?.();
    } catch {}
    try {
      win?.close();
    } catch {}
  };
}
