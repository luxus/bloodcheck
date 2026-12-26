const HOST_NAME = "io.vein.sync";
const WATCHED_COOKIES = new Set(["POESESSID", "cf_clearance"]);
const WATCHED_DOMAINS = ["pathofexile.com", "pathofexile2.com"];
const SYNC_URLS = ["https://www.pathofexile.com", "https://pathofexile2.com"];
const DEBOUNCE_MS = 500;

let debounceTimer = null;
let badgeTimer = null;
let activeSync = null;
let pendingSync = false;
let pendingForce = false;

function isWatchedDomain(domain) {
  const normalized = (domain || "").replace(/^\./, "").toLowerCase();
  return WATCHED_DOMAINS.some(
    (d) => normalized === d || normalized.endsWith(`.${d}`),
  );
}

function isPrimaryDomain(domain) {
  const normalized = (domain || "").replace(/^\./, "").toLowerCase();
  return normalized === "pathofexile.com" || normalized.endsWith(".pathofexile.com");
}

async function getCookieValue(name) {
  let matches = [];
  try {
    matches = await chrome.cookies.getAll({ name, partitionKey: {} });
  } catch {
    try {
      matches = await chrome.cookies.getAll({ name });
    } catch {
      matches = [];
    }
  }
  const candidates = matches
    .filter(
      (c) =>
        isWatchedDomain(c.domain) &&
        typeof c.value === "string" &&
        c.value.trim().length > 0,
    )
    .sort((a, b) => {
      const aPrimary = isPrimaryDomain(a.domain) ? 1 : 0;
      const bPrimary = isPrimaryDomain(b.domain) ? 1 : 0;
      if (aPrimary !== bPrimary) return bPrimary - aPrimary;
      return (b.expirationDate || 0) - (a.expirationDate || 0);
    });
  if (candidates.length > 0) {
    return candidates[0].value.trim();
  }

  for (const url of SYNC_URLS) {
    try {
      const cookie = await chrome.cookies.get({ url, name });
      if (cookie && typeof cookie.value === "string" && cookie.value.trim()) {
        return cookie.value.trim();
      }
    } catch {
      // Ignore host lookup failure and try the next origin.
    }
  }
  return null;
}

async function readSessionCookies() {
  const [poesessid, cf_clearance] = await Promise.all([
    getCookieValue("POESESSID"),
    getCookieValue("cf_clearance"),
  ]);
  return {
    poesessid,
    cf_clearance,
    user_agent: navigator.userAgent || "",
  };
}

async function sha256Hex(input) {
  const data = new TextEncoder().encode(input);
  const digest = await crypto.subtle.digest("SHA-256", data);
  return Array.from(new Uint8Array(digest), (b) =>
    b.toString(16).padStart(2, "0"),
  ).join("");
}

function sendNative(payload) {
  return new Promise((resolve, reject) => {
    chrome.runtime.sendNativeMessage(HOST_NAME, payload, (response) => {
      const err = chrome.runtime.lastError;
      if (err) {
        reject(new Error(err.message || "native host unreachable"));
        return;
      }
      resolve(response || { ok: false, error: "empty response" });
    });
  });
}

function flashBadge(ok) {
  if (badgeTimer) clearTimeout(badgeTimer);
  chrome.action.setBadgeText({ text: ok ? "OK" : "!" });
  chrome.action.setBadgeBackgroundColor({
    color: ok ? "#2e7d32" : "#b71c1c",
  });
  badgeTimer = setTimeout(() => {
    chrome.action.setBadgeText({ text: "" });
    badgeTimer = null;
  }, 4000);
}

async function recordStatus(status) {
  await chrome.storage.local.set({ lastSync: status });
}

async function runSync(force) {
  const cookies = await readSessionCookies();
  if (!cookies.poesessid && !cookies.cf_clearance) {
    const status = {
      ok: false,
      time: new Date().toISOString(),
      has_poesessid: false,
      has_cf_clearance: false,
      daemon_notified: false,
      error: "No POESESSID or cf_clearance cookie found in browser.",
    };
    await recordStatus(status);
    if (force) flashBadge(false);
    return status;
  }

  const fingerprint = await sha256Hex(
    `${cookies.poesessid || ""}|${cookies.cf_clearance || ""}|${cookies.user_agent}`,
  );
  if (!force) {
    const cached = await chrome.storage.session.get("lastFingerprint");
    if (cached.lastFingerprint === fingerprint) {
      const prev = await chrome.storage.local.get("lastSync");
      return (
        prev.lastSync || {
          ok: true,
          skipped: true,
          has_poesessid: Boolean(cookies.poesessid),
          has_cf_clearance: Boolean(cookies.cf_clearance),
        }
      );
    }
  }

  try {
    const resp = await sendNative({
      type: "sync",
      poesessid: cookies.poesessid,
      cf_clearance: cookies.cf_clearance,
      user_agent: cookies.user_agent,
    });
    const status = {
      ok: Boolean(resp.ok),
      time: new Date().toISOString(),
      daemon_notified: Boolean(resp.daemon_notified),
      has_poesessid: Boolean(resp.has_poesessid ?? cookies.poesessid),
      has_cf_clearance: Boolean(resp.has_cf_clearance ?? cookies.cf_clearance),
      error: resp.ok ? null : resp.error || "Sync rejected",
    };
    if (resp.ok) {
      await chrome.storage.session.set({ lastFingerprint: fingerprint });
    }
    await recordStatus(status);
    flashBadge(status.ok);
    return status;
  } catch (err) {
    const status = {
      ok: false,
      time: new Date().toISOString(),
      daemon_notified: false,
      has_poesessid: Boolean(cookies.poesessid),
      has_cf_clearance: Boolean(cookies.cf_clearance),
      error: err instanceof Error ? err.message : String(err),
    };
    await recordStatus(status);
    flashBadge(false);
    return status;
  }
}

function syncNow(force) {
  if (activeSync) {
    pendingSync = true;
    pendingForce = pendingForce || Boolean(force);
    return activeSync;
  }
  activeSync = (async () => {
    let result = await runSync(Boolean(force));
    while (pendingSync) {
      const nextForce = pendingForce;
      pendingSync = false;
      pendingForce = false;
      result = await runSync(nextForce);
    }
    return result;
  })().finally(() => {
    activeSync = null;
  });
  return activeSync;
}

async function getStatus() {
  const [cookies, stored] = await Promise.all([
    readSessionCookies(),
    chrome.storage.local.get("lastSync"),
  ]);
  let hostOk = false;
  let daemonRunning = false;
  let hostError = null;
  try {
    const ping = await sendNative({ type: "ping" });
    hostOk = Boolean(ping.ok);
    daemonRunning = Boolean(ping.daemon_running);
  } catch (err) {
    hostError = err instanceof Error ? err.message : String(err);
  }
  return {
    has_poesessid: Boolean(cookies.poesessid),
    has_cf_clearance: Boolean(cookies.cf_clearance),
    host_ok: hostOk,
    daemon_running: daemonRunning,
    host_error: hostError,
    last_sync: stored.lastSync || null,
  };
}

chrome.cookies.onChanged.addListener((changeInfo) => {
  if (changeInfo.removed) return;
  const cookie = changeInfo.cookie;
  if (!cookie || !WATCHED_COOKIES.has(cookie.name)) return;
  if (!isWatchedDomain(cookie.domain)) return;
  if (debounceTimer) clearTimeout(debounceTimer);
  debounceTimer = setTimeout(() => {
    debounceTimer = null;
    void syncNow(false);
  }, DEBOUNCE_MS);
});

chrome.runtime.onStartup.addListener(() => {
  void chrome.action.setBadgeText({ text: "" });
});

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (!message || typeof message !== "object") return false;
  if (message.type === "sync-now") {
    void syncNow(true).then(sendResponse, (err) => {
      sendResponse({
        ok: false,
        error: err instanceof Error ? err.message : String(err),
      });
    });
    return true;
  }
  if (message.type === "get-status") {
    void getStatus().then(sendResponse, (err) => {
      sendResponse({
        has_poesessid: false,
        has_cf_clearance: false,
        host_ok: false,
        daemon_running: false,
        host_error: err instanceof Error ? err.message : String(err),
        last_sync: null,
      });
    });
    return true;
  }
  return false;
});
