function setPill(id, text, cls) {
  const el = document.getElementById(id);
  el.textContent = text;
  el.className = `pill ${cls}`;
}

function formatTime(iso) {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function renderStatus(status) {
  if (!status || typeof status !== "object") {
    const msgEl = document.getElementById("status-msg");
    msgEl.textContent = "No response from extension background worker.";
    msgEl.className = "msg error";
    return;
  }
  setPill(
    "poesessid",
    status.has_poesessid ? "present" : "missing",
    status.has_poesessid ? "ok" : "err",
  );
  setPill(
    "cf",
    status.has_cf_clearance ? "present" : "optional",
    status.has_cf_clearance ? "ok" : "muted",
  );
  if (!status.host_ok) {
    setPill("daemon", "host error", "err");
  } else if (status.daemon_running) {
    setPill("daemon", "running", "ok");
  } else {
    setPill("daemon", "stopped", "warn");
  }

  const msgEl = document.getElementById("status-msg");
  if (status.host_error) {
    msgEl.textContent = status.host_error;
    msgEl.className = "msg error";
  } else if (status.last_sync && status.last_sync.error) {
    msgEl.textContent = status.last_sync.error;
    msgEl.className = "msg error";
  } else if (status.last_sync && status.last_sync.time) {
    const t = formatTime(status.last_sync.time);
    msgEl.textContent = status.last_sync.daemon_notified
      ? `Last sync: ${t} (daemon reloaded)`
      : `Last sync: ${t} (saved to disk)`;
    msgEl.className = "msg";
  } else {
    msgEl.textContent = "Ready. Auto-syncs when cookies change.";
    msgEl.className = "msg";
  }
}

async function refresh() {
  try {
    const status = await chrome.runtime.sendMessage({ type: "get-status" });
    renderStatus(status);
  } catch (err) {
    const msgEl = document.getElementById("status-msg");
    msgEl.textContent = err instanceof Error ? err.message : String(err);
    msgEl.className = "msg error";
  }
}

document.getElementById("sync-btn").addEventListener("click", async () => {
  const btn = document.getElementById("sync-btn");
  const msgEl = document.getElementById("status-msg");
  btn.disabled = true;
  msgEl.textContent = "Syncing…";
  msgEl.className = "msg";
  try {
    const result = await chrome.runtime.sendMessage({ type: "sync-now" });
    if (result && result.ok) {
      msgEl.textContent = result.daemon_notified
        ? "Synced and reloaded in vein."
        : "Saved locally (start vein to use).";
      msgEl.className = "msg";
    } else {
      msgEl.textContent = (result && result.error) || "Sync failed";
      msgEl.className = "msg error";
    }
    await refresh();
  } catch (err) {
    msgEl.textContent = err instanceof Error ? err.message : String(err);
    msgEl.className = "msg error";
  } finally {
    btn.disabled = false;
  }
});

document.getElementById("trade-btn").addEventListener("click", () => {
  void chrome.tabs.create({ url: "https://www.pathofexile.com/trade2" });
});

void refresh();
