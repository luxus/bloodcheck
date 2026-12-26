import { connect } from "cloudflare:sockets";

interface Env {
  ASSETS: Fetcher;
  GITHUB_ISSUES_TOKEN?: string;
}

const MAX_REPORT_BYTES = 24 * 1024;
const MAX_SOCKET_RESPONSE_BYTES = 2 * 1024 * 1024;
const RATE_LIMIT_MAX = 3;
const RATE_LIMIT_WINDOW_SEC = 900;
const DEDUPE_TTL_SEC = 3600;

interface ReportPayload {
  title?: unknown;
  body?: unknown;
  raw_text?: unknown;
  website?: unknown;
}

interface RateLimitState {
  count: number;
  resetAt: number;
}

interface CachedIssueRef {
  number: number;
  url: string;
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
  tag: "v0.8.1",
  name: "Vein v0.8.1",
  publishedAt: "2026-12-26T15:50:00Z",
  htmlUrl: "https://github.com/luxus/vein/releases",
  source: "fallback",
  assets: [
    {
      name: "vein-0.8.1-x86_64.flatpak",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.8.1",
      platform: "linux-flatpak",
    },
    {
      name: "vein-0.8.1-x86_64-unknown-linux-gnu.tar.gz",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.8.1",
      platform: "linux-tarball",
    },
    {
      name: "vein-0.8.1-windows-x86_64-setup.exe",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.8.1",
      platform: "windows-installer",
    },
    {
      name: "vein-0.8.1-windows-x86_64.zip",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.8.1",
      platform: "windows-zip",
    },
    {
      name: "vein-chrome-sync.zip",
      size: 0,
      url: "https://github.com/luxus/vein/releases/tag/v0.8.1",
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
      "Referrer-Policy": "no-referrer",
    },
  });
}

function concatBytes(parts: Uint8Array[], totalLen: number): Uint8Array {
  const out = new Uint8Array(totalLen);
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.byteLength;
  }
  return out;
}

function findHeaderBoundary(buf: Uint8Array): number {
  for (let i = 0; i + 3 < buf.byteLength; i++) {
    if (buf[i] === 13 && buf[i + 1] === 10 && buf[i + 2] === 13 && buf[i + 3] === 10) {
      return i;
    }
  }
  return -1;
}

function decodeChunked(raw: Uint8Array): Uint8Array {
  const chunks: Uint8Array[] = [];
  let total = 0;
  let pos = 0;
  while (pos < raw.byteLength) {
    let lineEnd = -1;
    for (let i = pos; i + 1 < raw.byteLength; i++) {
      if (raw[i] === 13 && raw[i + 1] === 10) {
        lineEnd = i;
        break;
      }
    }
    if (lineEnd === -1) break;
    const sizeLine = new TextDecoder().decode(raw.subarray(pos, lineEnd));
    const semiIdx = sizeLine.indexOf(";");
    const hexPart = (semiIdx >= 0 ? sizeLine.slice(0, semiIdx) : sizeLine).trim();
    const size = Number.parseInt(hexPart, 16);
    if (!Number.isFinite(size) || size < 0) break;
    pos = lineEnd + 2;
    if (size === 0) break;
    if (pos + size > raw.byteLength) {
      const slice = raw.subarray(pos);
      chunks.push(slice);
      total += slice.byteLength;
      break;
    }
    const slice = raw.subarray(pos, pos + size);
    chunks.push(slice);
    total += slice.byteLength;
    pos += size;
    if (pos + 1 < raw.byteLength && raw[pos] === 13 && raw[pos + 1] === 10) {
      pos += 2;
    }
  }
  return concatBytes(chunks, total);
}

async function httpsRequestViaSocket(
  hostname: string,
  path: string,
  method: "GET" | "POST",
  headers: Record<string, string>,
  body?: string,
): Promise<{ status: number; bodyText: string }> {
  if (/[\r\n]/.test(hostname) || /[\r\n]/.test(path)) {
    throw new Error("Invalid request target");
  }
  const encoder = new TextEncoder();
  const bodyBytes = encoder.encode(body ?? "");
  const headerLines = [
    `${method} ${path} HTTP/1.1`,
    `Host: ${hostname}`,
    "Accept-Encoding: identity",
    "Connection: close",
  ];
  for (const [k, v] of Object.entries(headers)) {
    if (/[\r\n]/.test(k) || /[\r\n]/.test(v)) {
      throw new Error("Invalid header value");
    }
    const lower = k.toLowerCase();
    if (lower === "host" || lower === "accept-encoding" || lower === "connection" || lower === "content-length") {
      continue;
    }
    headerLines.push(`${k}: ${v}`);
  }
  if (method === "POST" || bodyBytes.byteLength > 0) {
    headerLines.push(`Content-Length: ${bodyBytes.byteLength}`);
  }
  const headBytes = encoder.encode(`${headerLines.join("\r\n")}\r\n\r\n`);
  const reqBytes = concatBytes([headBytes, bodyBytes], headBytes.byteLength + bodyBytes.byteLength);

  const socket = connect({ hostname, port: 443 }, { secureTransport: "on", allowHalfOpen: false });
  try {
    const writer = socket.writable.getWriter();
    await writer.write(reqBytes);
    writer.releaseLock();

    const reader = socket.readable.getReader();
    const parts: Uint8Array[] = [];
    let total = 0;
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      if (value && value.byteLength > 0) {
        total += value.byteLength;
        if (total > MAX_SOCKET_RESPONSE_BYTES) {
          throw new Error("Socket response exceeded limit");
        }
        parts.push(value);
      }
    }
    reader.releaseLock();

    const full = concatBytes(parts, total);
    const boundary = findHeaderBoundary(full);
    if (boundary < 0) {
      throw new Error("Malformed HTTP response");
    }
    const headText = new TextDecoder().decode(full.subarray(0, boundary));
    const lines = headText.split("\r\n");
    const statusMatch = /^HTTP\/1\.[01]\s+(\d{3})/.exec(lines[0] ?? "");
    if (!statusMatch) {
      throw new Error("Invalid HTTP status line");
    }
    const status = Number.parseInt(statusMatch[1], 10);
    let isChunked = false;
    for (let i = 1; i < lines.length; i++) {
      const colon = lines[i].indexOf(":");
      if (colon < 0) continue;
      const key = lines[i].slice(0, colon).trim().toLowerCase();
      const val = lines[i].slice(colon + 1).trim().toLowerCase();
      if (key === "transfer-encoding" && val.includes("chunked")) {
        isChunked = true;
      }
    }
    const rawBodyBytes = full.subarray(boundary + 4);
    const decodedBytes = isChunked ? decodeChunked(rawBodyBytes) : rawBodyBytes;
    return { status, bodyText: new TextDecoder().decode(decodedBytes) };
  } finally {
    try {
      await socket.close();
    } catch {
      // Ignore close errors.
    }
  }
}

async function githubApiRequest(
  path: string,
  opts: { method: "GET" | "POST"; headers: Record<string, string>; body?: string; cacheTtl?: number },
): Promise<{ status: number; bodyText: string }> {
  const init: RequestInit = {
    method: opts.method,
    headers: opts.headers,
  };
  if (opts.body !== undefined) {
    init.body = opts.body;
  }
  if (opts.method === "GET" && opts.cacheTtl) {
    init.cf = {
      cacheTtl: opts.cacheTtl,
      cacheEverything: true,
    };
  }
  const res = await fetch(`https://api.github.com${path}`, init);
  if (res.status !== 525) {
    return { status: res.status, bodyText: await res.text() };
  }
  console.warn("GitHub fetch returned 525 (workerd#7042), falling back to cloudflare:sockets");
  return httpsRequestViaSocket("api.github.com", path, opts.method, opts.headers, opts.body);
}

async function handleLatestRelease(): Promise<Response> {
  try {
    const { status, bodyText } = await githubApiRequest("/repos/luxus/vein/releases/latest", {
      method: "GET",
      headers: {
        "User-Agent": "vein-site/0.8.1",
        Accept: "application/vnd.github+json",
      },
      cacheTtl: 300,
    });
    if (status < 200 || status >= 300) {
      return jsonResponse(FALLBACK_RELEASE, "public, max-age=120");
    }
    const raw = JSON.parse(bodyText) as GitHubRelease;
    const assets: NormalizedAsset[] = Array.isArray(raw.assets)
      ? raw.assets
          .filter((a) => typeof a.browser_download_url === "string" && a.browser_download_url.startsWith("https://github.com/"))
          .map((a) => ({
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
        "User-Agent": "vein-site/0.8.1 (+https://github.com/luxus/vein)",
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
    const isPosFinite = (v: unknown): v is number =>
      typeof v === "number" && Number.isFinite(v) && v > 0;
    const selected =
      raw.find((l) => l.IsCurrent === true && typeof l.Value === "string" && !l.Value.startsWith("HC ") && isPosFinite(l.DivinePrice)) ??
      raw.find((l) => l.IsCurrent === true && isPosFinite(l.DivinePrice)) ??
      raw.find((l) => isPosFinite(l.DivinePrice));
    if (!selected || !isPosFinite(selected.DivinePrice)) {
      return jsonResponse(FALLBACK_ECONOMY, "public, max-age=180");
    }

    const league = selected.Value || FALLBACK_ECONOMY.league;
    const divineInExalts = Math.round(selected.DivinePrice * 10) / 10;
    const chaosInExalts =
      isPosFinite(selected.ChaosDivinePrice)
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

function getWorkerCache(): Cache | null {
  return (caches as unknown as { default?: Cache }).default ?? null;
}

async function sha256Hex(input: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(input));
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

function isAllowedReportOrigin(request: Request, url: URL): boolean {
  const origin = request.headers.get("Origin")?.trim() ?? "";
  if (!origin) return false;
  if (origin === "https://vein.luxus.ai") return true;
  if (url.hostname === "localhost" || url.hostname === "127.0.0.1") {
    return origin.startsWith("http://localhost:") || origin.startsWith("http://127.0.0.1:");
  }
  return false;
}

function looksLikePoe2Item(rawText: string): boolean {
  if (rawText.length < 20 || rawText.length > 8000) return false;
  if (!/^-{6,}$/m.test(rawText)) return false;
  const nonEmpty = rawText
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
  if (nonEmpty.length < 4) return false;
  const headerLines = nonEmpty.slice(0, 4);
  return headerLines.some((line) => /^[^:\n]{2,40}:\s+\S+/.test(line));
}

function sanitizeMentions(text: string): string {
  return text.replace(/(^|[\s(>])@([a-zA-Z0-9](?:[a-zA-Z0-9-]{0,38}))/g, "$1`@$2`");
}

async function handleReport(
  request: Request,
  env: Env,
  ctx: ExecutionContext,
  url: URL,
): Promise<Response> {
  if (request.method !== "POST") {
    return jsonResponse({ ok: false, error: "method_not_allowed" }, "no-store", 405);
  }
  if (!isAllowedReportOrigin(request, url)) {
    return jsonResponse({ ok: false, error: "invalid_origin" }, "no-store", 403);
  }
  const contentType = request.headers.get("Content-Type") ?? "";
  if (!contentType.toLowerCase().includes("application/json")) {
    return jsonResponse({ ok: false, error: "unsupported_media_type" }, "no-store", 415);
  }

  const contentLength = Number(request.headers.get("Content-Length") ?? "0");
  if (Number.isFinite(contentLength) && contentLength > MAX_REPORT_BYTES) {
    return jsonResponse({ ok: false, error: "payload_too_large" }, "no-store", 413);
  }
  const rawBody = await request.text();
  if (new TextEncoder().encode(rawBody).byteLength > MAX_REPORT_BYTES) {
    return jsonResponse({ ok: false, error: "payload_too_large" }, "no-store", 413);
  }

  let payload: ReportPayload;
  try {
    const parsed: unknown = JSON.parse(rawBody);
    if (!parsed || typeof parsed !== "object") {
      return jsonResponse({ ok: false, error: "invalid_json" }, "no-store", 400);
    }
    payload = parsed as ReportPayload;
  } catch {
    return jsonResponse({ ok: false, error: "invalid_json" }, "no-store", 400);
  }

  if (typeof payload.website === "string" && payload.website.trim().length > 0) {
    return jsonResponse({ ok: false, error: "invalid_request" }, "no-store", 400);
  }

  const rawTitle = typeof payload.title === "string" ? payload.title.trim() : "";
  const rawBodyMd = typeof payload.body === "string" ? payload.body.trim() : "";
  const rawText = typeof payload.raw_text === "string" ? payload.raw_text.trim() : "";

  if (
    rawTitle.length < 1 ||
    rawTitle.length > 140 ||
    rawBodyMd.length < 40 ||
    rawBodyMd.length > 16000 ||
    !rawBodyMd.includes("### Raw Item Clipboard") ||
    !looksLikePoe2Item(rawText)
  ) {
    return jsonResponse({ ok: false, error: "invalid_item_report" }, "no-store", 400);
  }

  const finalTitle = `[Item report] ${rawTitle.replace(/^\[Item report\]\s*/i, "").slice(0, 120)}`;

  const token = env.GITHUB_ISSUES_TOKEN?.trim();
  if (!token) {
    return jsonResponse({ ok: false, error: "not_configured" }, "no-store", 503);
  }

  const cache = getWorkerCache();
  let dedupeKey: Request | null = null;
  let ipKey: Request | null = null;
  let nextRateState: RateLimitState | null = null;

  if (cache) {
    const dedupeHash = await sha256Hex(`${rawText}\n${rawBodyMd}`);
    dedupeKey = new Request(`https://vein-ratelimit.internal/report/dedupe/${dedupeHash}`);
    const cachedIssueRes = await cache.match(dedupeKey);
    if (cachedIssueRes) {
      try {
        const cached = (await cachedIssueRes.json()) as Partial<CachedIssueRef>;
        if (typeof cached.number === "number" && typeof cached.url === "string") {
          return jsonResponse(
            { ok: true, duplicate: true, number: cached.number, url: cached.url },
            "no-store",
            200,
          );
        }
      } catch {
        // Ignore malformed cache entry.
      }
    }

    const ip =
      request.headers.get("CF-Connecting-IP") ||
      request.headers.get("X-Forwarded-For")?.split(",")[0]?.trim() ||
      "unknown";
    const ipHash = await sha256Hex(`vein-report-ip:${ip}`);
    ipKey = new Request(`https://vein-ratelimit.internal/report/ip/${ipHash}`);
    const now = Date.now();
    let currentState: RateLimitState = {
      count: 0,
      resetAt: now + RATE_LIMIT_WINDOW_SEC * 1000,
    };
    const rateRes = await cache.match(ipKey);
    if (rateRes) {
      try {
        const parsed = (await rateRes.json()) as Partial<RateLimitState>;
        if (
          typeof parsed.count === "number" &&
          typeof parsed.resetAt === "number" &&
          now < parsed.resetAt
        ) {
          currentState = { count: parsed.count, resetAt: parsed.resetAt };
        }
      } catch {
        // Ignore malformed cache entry.
      }
    }
    if (currentState.count >= RATE_LIMIT_MAX && now < currentState.resetAt) {
      const retryAfterSec = Math.max(1, Math.ceil((currentState.resetAt - now) / 1000));
      return new Response(
        JSON.stringify({ ok: false, error: "rate_limited", retryAfterSec }),
        {
          status: 429,
          headers: {
            "Content-Type": "application/json; charset=utf-8",
            "Cache-Control": "no-store",
            "X-Content-Type-Options": "nosniff",
            "Retry-After": String(retryAfterSec),
          },
        },
      );
    }
    nextRateState = {
      count: currentState.count + 1,
      resetAt: currentState.resetAt,
    };
  }

  const issueBody = `${sanitizeMentions(rawBodyMd)}\n\n---\n_Submitted anonymously via [vein.luxus.ai](https://vein.luxus.ai/#demo) (\`Something wrong?\`)._`;

  let ghRes: { status: number; bodyText: string };
  try {
    ghRes = await githubApiRequest("/repos/luxus/vein/issues", {
      method: "POST",
      headers: {
        Authorization: `Bearer ${token}`,
        "User-Agent": "vein-site/0.8.1",
        Accept: "application/vnd.github+json",
        "X-GitHub-Api-Version": "2022-11-28",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({
        title: finalTitle,
        body: issueBody,
        labels: ["bug", "web-report"],
      }),
    });
  } catch (err) {
    console.error("GitHub issue request error:", err instanceof Error ? err.message : String(err));
    return jsonResponse({ ok: false, error: "upstream_failed" }, "no-store", 502);
  }

  if (ghRes.status < 200 || ghRes.status >= 300) {
    console.error("GitHub issue creation failed:", ghRes.status);
    return jsonResponse({ ok: false, error: "upstream_failed" }, "no-store", 502);
  }

  let created: { number?: unknown; html_url?: unknown };
  try {
    created = JSON.parse(ghRes.bodyText) as { number?: unknown; html_url?: unknown };
  } catch {
    return jsonResponse({ ok: false, error: "upstream_failed" }, "no-store", 502);
  }

  if (typeof created.number !== "number" || typeof created.html_url !== "string") {
    return jsonResponse({ ok: false, error: "upstream_failed" }, "no-store", 502);
  }

  if (cache && dedupeKey && ipKey && nextRateState) {
    const rateTtlSec = Math.max(1, Math.ceil((nextRateState.resetAt - Date.now()) / 1000));
    const cacheWrites = Promise.all([
      cache.put(
        dedupeKey,
        new Response(JSON.stringify({ number: created.number, url: created.html_url }), {
          headers: {
            "Content-Type": "application/json",
            "Cache-Control": `public, max-age=${DEDUPE_TTL_SEC}`,
          },
        }),
      ),
      cache.put(
        ipKey,
        new Response(JSON.stringify(nextRateState), {
          headers: {
            "Content-Type": "application/json",
            "Cache-Control": `public, max-age=${rateTtlSec}`,
          },
        }),
      ),
    ]);
    ctx.waitUntil(cacheWrites);
  }

  return jsonResponse(
    { ok: true, duplicate: false, number: created.number, url: created.html_url },
    "no-store",
    201,
  );
}

export default {
  async fetch(request: Request, env: Env, ctx: ExecutionContext): Promise<Response> {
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
    if (url.pathname === "/api/report/status") {
      return jsonResponse(
        { ok: true, configured: Boolean(env.GITHUB_ISSUES_TOKEN?.trim()) },
        "no-store",
      );
    }
    if (url.pathname === "/api/report") {
      return handleReport(request, env, ctx, url);
    }
    if (url.pathname.startsWith("/api/")) {
      return jsonResponse({ ok: false, error: "not_found" }, "no-store", 404);
    }
    return env.ASSETS.fetch(request);
  },
} satisfies ExportedHandler<Env>;
