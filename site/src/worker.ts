interface Env {
  ASSETS: Fetcher;
}

interface GitHubAsset {
  name: string;
  size: number;
  browser_download_url: string;
}

interface GitHubRelease {
  tag_name: string;
  name: string;
  published_at: string;
  html_url: string;
  assets: GitHubAsset[];
}

interface NormalizedAsset {
  name: string;
  size: number;
  url: string;
  platform: "linux-flatpak" | "linux-appimage" | "linux-tarball" | "windows-installer" | "windows-zip" | "chrome-extension" | "other";
}

interface ReleaseResponse {
  tag: string;
  name: string;
  publishedAt: string;
  htmlUrl: string;
  source: "github" | "fallback";
  assets: NormalizedAsset[];
}

interface Poe2ScoutLeague {
  Value?: string;
  ShortName?: string;
  IsCurrent?: boolean;
  DivinePrice?: number;
  ChaosDivinePrice?: number;
  BaseCurrencyIconUrl?: string;
  DivineCurrencyIconUrl?: string;
  ChaosCurrencyIconUrl?: string;
}

interface EconomyEntry {
  name: string;
  chaosValue: number;
  divineRatio: number;
  changePct: number;
  iconUrl: string;
}

interface EconomyResponse {
  ok: boolean;
  league: string;
  source: "poe2scout" | "fallback";
  divineInExalts: number;
  items: EconomyEntry[];
}

const FALLBACK_RELEASE: ReleaseResponse = {
  tag: "v0.7.1",
  name: "Vein v0.7.1",
  publishedAt: "2026-12-25T22:30:00Z",
  htmlUrl: "https://github.com/luxus/vein/releases",
  source: "fallback",
  assets: [
    {
      name: "vein-0.7.1-x86_64.flatpak",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.7.1",
      platform: "linux-flatpak",
    },
    {
      name: "vein-0.7.1-x86_64-unknown-linux-gnu.tar.gz",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.7.1",
      platform: "linux-tarball",
    },
    {
      name: "vein-0.7.1-windows-x86_64-setup.exe",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.7.1",
      platform: "windows-installer",
    },
    {
      name: "vein-0.7.1-windows-x86_64.zip",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.7.1",
      platform: "windows-zip",
    },
    {
      name: "vein-chrome-sync.zip",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.7.1",
      platform: "chrome-extension",
    },
  ],
};

const FALLBACK_ECONOMY: EconomyResponse = {
  ok: true,
  league: "Conquerors of Wraeclast",
  source: "fallback",
  divineInExalts: 373,
  items: [
    { name: "Divine Orb", chaosValue: 373, divineRatio: 1, changePct: 0, iconUrl: "" },
    { name: "Exalted Orb", chaosValue: 1, divineRatio: 0.0027, changePct: 0, iconUrl: "" },
    { name: "Chaos Orb", chaosValue: 14.7, divineRatio: 0.0394, changePct: 0, iconUrl: "" },
  ],
};

function classifyPlatform(name: string): NormalizedAsset["platform"] {
  const low = name.toLowerCase();
  if (low.includes("chrome") || low.includes("extension")) return "chrome-extension";
  if (low.endsWith(".flatpak")) return "linux-flatpak";
  if (low.endsWith(".appimage")) return "linux-appimage";
  if (low.includes("linux") && (low.endsWith(".tar.gz") || low.endsWith(".tgz"))) return "linux-tarball";
  if (low.includes("win") && low.endsWith("-setup.exe")) return "windows-installer";
  if (low.includes("win") && low.endsWith(".zip")) return "windows-zip";
  return "other";
}

function jsonResponse(body: unknown, cacheControl: string, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": cacheControl,
      "X-Content-Type-Options": "nosniff",
    },
  });
}

async function handleLatestRelease(): Promise<Response> {
  try {
    const res = await fetch("https://api.github.com/repos/luxus/vein/releases/latest", {
      headers: {
        "User-Agent": "vein-site/0.7.1",
        Accept: "application/vnd.github+json",
      },
      cf: {
        cacheTtl: 300,
        cacheEverything: true,
      },
    });
    if (!res.ok) {
      return jsonResponse(FALLBACK_RELEASE, "public, max-age=120");
    }
    const raw = (await res.json()) as GitHubRelease;
    const assets: NormalizedAsset[] = Array.isArray(raw.assets)
      ? raw.assets.map((a) => ({
          name: a.name,
          size: a.size,
          url: a.browser_download_url,
          platform: classifyPlatform(a.name),
        }))
      : [];
    const payload: ReleaseResponse = {
      tag: raw.tag_name || FALLBACK_RELEASE.tag,
      name: raw.name || raw.tag_name || FALLBACK_RELEASE.name,
      publishedAt: raw.published_at || FALLBACK_RELEASE.publishedAt,
      htmlUrl: raw.html_url || FALLBACK_RELEASE.htmlUrl,
      source: "github",
      assets: assets.length > 0 ? assets : FALLBACK_RELEASE.assets,
    };
    return jsonResponse(payload, "public, max-age=300");
  } catch {
    return jsonResponse(FALLBACK_RELEASE, "public, max-age=60");
  }
}

async function handleEconomy(): Promise<Response> {
  try {
    const url = "https://api.poe2scout.com/poe2/Leagues";
    const res = await fetch(url, {
      headers: {
        "User-Agent": "vein-site/0.7.1 (+https://github.com/luxus/vein)",
        Accept: "application/json",
      },
      cf: {
        cacheTtl: 600,
        cacheEverything: true,
      },
    });
    if (!res.ok) {
      return jsonResponse(FALLBACK_ECONOMY, "public, max-age=180");
    }
    const raw = (await res.json()) as Poe2ScoutLeague[];
    if (!Array.isArray(raw) || raw.length === 0) {
      return jsonResponse(FALLBACK_ECONOMY, "public, max-age=180");
    }
    const selected =
      raw.find((l) => l.IsCurrent === true && typeof l.Value === "string" && !l.Value.startsWith("HC ") && typeof l.DivinePrice === "number" && l.DivinePrice > 0) ??
      raw.find((l) => l.IsCurrent === true && typeof l.DivinePrice === "number" && l.DivinePrice > 0) ??
      raw.find((l) => typeof l.DivinePrice === "number" && l.DivinePrice > 0);
    if (!selected || typeof selected.DivinePrice !== "number" || selected.DivinePrice <= 0) {
      return jsonResponse(FALLBACK_ECONOMY, "public, max-age=180");
    }

    const league = selected.Value || FALLBACK_ECONOMY.league;
    const divineInExalts = Math.round(selected.DivinePrice * 10) / 10;
    const chaosInExalts =
      typeof selected.ChaosDivinePrice === "number" && selected.ChaosDivinePrice > 0
        ? Math.round((selected.DivinePrice / selected.ChaosDivinePrice) * 100) / 100
        : 14.5;
    const cleanIcon = (u?: string): string =>
      typeof u === "string" && u.startsWith("https://web.poecdn.com/") ? u.replace("poecdn.com//gen/", "poecdn.com/gen/") : "";

    const payload: EconomyResponse = {
      ok: true,
      league,
      source: "poe2scout",
      divineInExalts,
      items: [
        {
          name: "Divine Orb",
          chaosValue: divineInExalts,
          divineRatio: 1,
          changePct: 0,
          iconUrl: cleanIcon(selected.DivineCurrencyIconUrl),
        },
        {
          name: "Exalted Orb",
          chaosValue: 1,
          divineRatio: Math.round((1 / selected.DivinePrice) * 10000) / 10000,
          changePct: 0,
          iconUrl: cleanIcon(selected.BaseCurrencyIconUrl),
        },
        {
          name: "Chaos Orb",
          chaosValue: chaosInExalts,
          divineRatio: Math.round((chaosInExalts / selected.DivinePrice) * 10000) / 10000,
          changePct: 0,
          iconUrl: cleanIcon(selected.ChaosCurrencyIconUrl),
        },
      ],
    };
    return jsonResponse(payload, "public, max-age=600");
  } catch {
    return jsonResponse(FALLBACK_ECONOMY, "public, max-age=120");
  }
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    if (url.pathname === "/api/health") {
      return jsonResponse({ ok: true, service: "vein-site" }, "no-store");
    }
    if (url.pathname === "/api/latest-release") {
      return handleLatestRelease();
    }
    if (url.pathname === "/api/economy") {
      return handleEconomy();
    }
    if (url.pathname.startsWith("/api/")) {
      return jsonResponse({ ok: false, error: "not_found" }, "no-store", 404);
    }
    return env.ASSETS.fetch(request);
  },
} satisfies ExportedHandler<Env>;
