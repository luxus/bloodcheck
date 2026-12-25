import "./styles.css";
import { loadVeinWasm } from "./wasm";
import { mountHeroSplash, attachButtonBloodDrip } from "./fx-canvas";
import { mountPlayground } from "./playground";

interface ReleaseAsset {
  name: string;
  size: number;
  url: string;
  platform: string;
}

interface ReleasePayload {
  tag: string;
  htmlUrl: string;
  assets: ReleaseAsset[];
}

interface EconomyPayload {
  ok: boolean;
  league: string;
  source: string;
  divineInExalts: number;
  items: Array<{ name: string; chaosValue: number; changePct: number }>;
}

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${Math.round(bytes / 1024)} KB`;
}

async function hydrateRelease(): Promise<void> {
  try {
    const res = await fetch("/api/latest-release");
    if (!res.ok) return;
    const data = (await res.json()) as ReleasePayload;
    const versionBadges = document.querySelectorAll<HTMLElement>("[data-release-tag]");
    versionBadges.forEach((el) => {
      el.textContent = data.tag;
    });
    const byPlatform = new Map<string, ReleaseAsset>();
    for (const a of data.assets) {
      byPlatform.set(a.platform, a);
    }
    const bindings: Array<[string, string]> = [
      ["linux-appimage", "[data-dl='linux-appimage']"],
      ["linux-tarball", "[data-dl='linux-tarball']"],
      ["windows-installer", "[data-dl='windows-installer']"],
      ["chrome-extension", "[data-dl='chrome-extension']"],
    ];
    for (const [platform, selector] of bindings) {
      const link = document.querySelector<HTMLAnchorElement>(selector);
      const asset =
        byPlatform.get(platform) ??
        (platform === "windows-installer" ? byPlatform.get("windows-zip") : undefined);
      if (link && asset) {
        link.href = asset.url;
        const meta = link.querySelector<HTMLElement>("[data-dl-meta]");
        if (meta && asset.size > 0) {
          meta.textContent = `${asset.name} · ${formatBytes(asset.size)}`;
        }
      }
    }
  } catch {
    // Keep static fallback links cleanly.
  }
}

async function hydrateEconomy(onDivine: (val: number) => void): Promise<void> {
  try {
    const res = await fetch("/api/economy");
    if (!res.ok) return;
    const data = (await res.json()) as EconomyPayload;
    if (!data.ok) return;
    onDivine(data.divineInExalts);
    const pill = document.querySelector<HTMLElement>("[data-econ-ticker]");
    if (pill) {
      const srcTag = data.source === "poe2scout" ? "live" : "snapshot";
      pill.textContent = `1 Divine ≈ ${data.divineInExalts} Ex · ${data.league} (${srcTag})`;
    }
  } catch {
    // Ignore transient network errors.
  }
}

function wireCopyButton(): void {
  const btn = document.querySelector<HTMLButtonElement>("[data-copy-nix]");
  if (!btn) return;
  const cmd = "nix run github:luxus/vein";
  btn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(cmd);
      const label = btn.querySelector<HTMLElement>("[data-copy-label]");
      if (label) {
        const prev = label.textContent ?? "Copy";
        label.textContent = "Copied";
        window.setTimeout(() => {
          label.textContent = prev;
        }, 1600);
      }
    } catch {
      // Clipboard API unavailable.
    }
  });
}

async function boot(): Promise<void> {
  wireCopyButton();
  let liveDivineExalts: number | null = null;
  void hydrateRelease();
  void hydrateEconomy((v) => {
    liveDivineExalts = v;
  });

  const heroCanvas = document.querySelector<HTMLCanvasElement>("#hero-splash-canvas");
  const wasmPill = document.querySelector<HTMLElement>("[data-wasm-pill]");
  const pgRoot = document.querySelector<HTMLElement>("#playground-root");

  try {
    const wasm = await loadVeinWasm("/vein-web.wasm");
    if (wasmPill) {
      wasmPill.textContent = `vein-web.wasm · ${(wasm.byteSize / 1024).toFixed(0)} KB · 0 host imports · Blood → wasm32`;
    }
    if (heroCanvas) {
      mountHeroSplash(heroCanvas, wasm);
    }
    document.querySelectorAll<HTMLElement>("[data-drip-btn]").forEach((btn) => {
      attachButtonBloodDrip(btn, wasm, btn.dataset.dripBtn === "primary");
    });
    if (pgRoot) {
      mountPlayground(pgRoot, wasm, () => liveDivineExalts);
    }
  } catch (err) {
    if (wasmPill) {
      wasmPill.textContent = `WASM failed to load: ${err instanceof Error ? err.message : String(err)}`;
    }
  }
}

void boot();
