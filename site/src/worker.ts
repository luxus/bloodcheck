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
  platform: "linux-appimage" | "linux-tarball" | "windows-installer" | "windows-zip" | "chrome-extension" | "other";
}

interface ReleaseResponse {
  tag: string;
  name: string;
  publishedAt: string;
  htmlUrl: string;
  source: "github" | "fallback";
  assets: NormalizedAsset[];
}

interface Poe2ScoutCurrencyItem {
  text?: string;
  apiId?: string;
  currentPrice?: number;
  priceLogs?: Array<{ price?: number }>;
  iconUrl?: string;
}

interface Poe2ScoutPayload {
  items?: Poe2ScoutCurrencyItem[];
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
  tag: "v0.7.0",
  name: "Vein v0.7.0",
  publishedAt: "2026-12-25T19:55:00Z",
  htmlUrl: "https://github.com/luxus/vein/releases",
  source: "fallback",
  assets: [
    {
      name: "vein-v0.7.0-x86_64.AppImage",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.7.0",
      platform: "linux-appimage",
    },
    {
      name: "vein-v0.7.0-linux-x86_64.tar.gz",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.7.0",
      platform: "linux-tarball",
    },
    {
      name: "vein-0.7.0-windows-x86_64-setup.exe",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.7.0",
      platform: "windows-installer",
    },
    {
      name: "vein-0.7.0-windows-x86_64.zip",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.7.0",
      platform: "windows-zip",
    },
    {
      name: "vein-chrome-sync-v0.7.0.zip",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.7.0",
      platform: "chrome-extension",
    },
  ],
};

const FALLBACK_ECONOMY: EconomyResponse = {
  ok: true,
  league: "Fate of the Vaal",
  source: "fallback",
  divineInExalts: 142,
  items: [
    { name: "Divine Orb", chaosValue: 142, divineRatio: 1, changePct: 4.2, iconUrl: "" },
    { name: "Exalted Orb", chaosValue: 1, divineRatio: 0.007, changePct: 0, iconUrl: "" },
    { name: "Regal Orb", chaosValue: 0.35, divineRatio: 0.0025, changePct: -2.1, iconUrl: "" },
    { name: "Chaos Orb", chaosValue: 2.8, divineRatio: 0.02, changePct: 6.4, iconUrl: "" },
    { name: "Mirror of Kalandra", chaosValue: 84200, divineRatio: 593, changePct: 11.8, iconUrl: "" },
  ],
};

function classifyPlatform(name: string): NormalizedAsset["platform"] {
  const low = name.toLowerCase();
  if (low.includes("chrome") || low.includes("extension")) return "chrome-extension";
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
        "User-Agent": "vein-site/0.7.0",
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
    const league = "Fate of the Vaal";
    const url = `https://poe2scout.com/api/items/currency/currency?league=${encodeURIComponent(league)}`;
    const res = await fetch(url, {
      headers: {
        "User-Agent": "vein-site/0.7.0",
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
    const raw = (await res.json()) as Poe2ScoutPayload;
    const list = Array.isArray(raw.items) ? raw.items : [];
    const wanted = new Set([
      "Divine Orb",
      "Exalted Orb",
      "Chaos Orb",
      "Regal Orb",
      "Vaal Orb",
      "Mirror of Kalandra",
    ]);
    const divineRow = list.find((it) => it.text === "Divine Orb");
    const divinePrice =
      typeof divineRow?.currentPrice === "number" && divineRow.currentPrice > 0
        ? divineRow.currentPrice
        : FALLBACK_ECONOMY.divineInExalts;

    const entries: EconomyEntry[] = [];
    for (const row of list) {
      const name = row.text ?? "";
      if (!wanted.has(name) || typeof row.currentPrice !== "number") continue;
      const logs = Array.isArray(row.priceLogs) ? row.priceLogs : [];
      const firstLog = logs.length > 0 ? logs[0]?.price : undefined;
      const prev = typeof firstLog === "number" && firstLog > 0 ? firstLog : row.currentPrice;
      const changePct = prev > 0 ? Math.round(((row.currentPrice - prev) / prev) * 1000) / 10 : 0;
      entries.push({
        name,
        chaosValue: Math.round(row.currentPrice * 100) / 100,
        divineRatio: Math.round((row.currentPrice / divinePrice) * 10000) / 10000,
        changePct,
        iconUrl: typeof row.iconUrl === "string" && row.iconUrl.startsWith("https://web.poecdn.com/") ? row.iconUrl : "",
      });
    }
    if (entries.length === 0) {
      return jsonResponse(FALLBACK_ECONOMY, "public, max-age=180");
    }
    const payload: EconomyResponse = {
      ok: true,
      league,
      source: "poe2scout",
      divineInExalts: Math.round(divinePrice * 10) / 10,
      items: entries,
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
