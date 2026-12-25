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
      ["linux-flatpak", "[data-dl='linux-flatpak']"],
      ["linux-tarball", "[data-dl='linux-tarball']"],
      ["windows-installer", "[data-dl='windows-installer']"],
      ["windows-zip", "[data-dl='windows-zip']"],
      ["chrome-extension", "[data-dl='chrome-extension']"],
    ];
    for (const [platform, selector] of bindings) {
      const link = document.querySelector<HTMLAnchorElement>(selector);
      const asset =
        byPlatform.get(platform) ??
        (platform === "linux-flatpak" ? byPlatform.get("linux-tarball") : undefined) ??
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

function wireCopyButtons(): void {
  const bind = (btn: HTMLButtonElement, cmd: string) => {
    btn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(cmd);
        const label = btn.querySelector<HTMLElement>("span") ?? btn;
        const prev = label.textContent ?? "Copy";
        label.textContent = "Copied";
        window.setTimeout(() => {
          label.textContent = prev;
        }, 1600);
      } catch {
        // Clipboard API unavailable.
      }
    });
  };
  const heroBtn = document.querySelector<HTMLButtonElement>("[data-copy-nix]");
  if (heroBtn) bind(heroBtn, "nix run github:luxus/vein");
  document.querySelectorAll<HTMLButtonElement>("[data-copy-cmd]").forEach((btn) => {
    const cmd = btn.dataset.copyCmd;
    if (cmd) bind(btn, cmd);
  });
}

async function boot(): Promise<void> {
  wireCopyButtons();
  void hydrateRelease();
  void hydrateEconomy(() => {});

  const heroCanvas = document.querySelector<HTMLCanvasElement>("#hero-splash-canvas");
  const wasmPill = document.querySelector<HTMLElement>("[data-wasm-pill]");
  const pgRoot = document.querySelector<HTMLElement>("#playground-root");

  if (pgRoot) {
    void mountPlayground(pgRoot);
  }

  try {
    const wasm = await loadVeinWasm(`/vein-web.wasm?v=${__VEIN_WEB_HASH__}`);
    if (wasmPill) {
      wasmPill.textContent = `WebAssembly live · ${(wasm.byteSize / 1024).toFixed(0)} KB · 0 host imports`;
    }
    if (heroCanvas) {
      mountHeroSplash(heroCanvas, wasm);
    }
    document.querySelectorAll<HTMLElement>("[data-drip-btn]").forEach((btn) => {
      attachButtonBloodDrip(btn, wasm, btn.dataset.dripBtn === "primary");
    });
  } catch (err) {
    if (wasmPill) {
      wasmPill.textContent = `WASM failed to load: ${err instanceof Error ? err.message : String(err)}`;
    }
  }
}

void boot();
