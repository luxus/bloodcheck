# Privacy Policy — Vein Sync

**Last updated:** December 26, 2026

Vein Sync is a companion browser extension for the open-source [vein](https://github.com/luxus/vein) Path of Exile 2 desktop price checker.

## Summary

- **100% local-only:** Vein Sync never sends any data to an external server, developer-operated backend, or third party.
- **No analytics, ads, or telemetry.**
- **No remote code execution:** all code is bundled inside the extension package (`extensions/chrome-sync/`).

## What Data Is Accessed

Vein Sync accesses the following data **only** for `pathofexile.com` and `pathofexile2.com` (`manifest.json` `host_permissions`):

- The `POESESSID` session cookie
- The optional `cf_clearance` cookie
- Your browser's `User-Agent` header string

## How Data Is Used & Stored

1. **Local Native Messaging (`io.vein.sync`):** Whenever these cookies change or you click **Sync now**, the extension sends them exclusively over Chrome Native Messaging (local stdio pipe) to the locally installed `vein-chrome-sync` binary on your own computer. Concurrent `syncNow` triggers are serialized inside `background.js` so cookie updates never race.
2. **Local desktop storage:** The `vein-chrome-sync` host and `vein` desktop app write credentials solely to a private local file on your machine:
   - Linux: `$XDG_STATE_HOME/vein/credentials.json` (fallback: `$HOME/.local/state/vein/credentials.json`, file mode `0600`)
   - Windows: `%APPDATA%\vein\credentials.json` (fallback: `%LOCALAPPDATA%\vein\credentials.json`)
3. **Browser extension storage:**
   - `chrome.storage.local` stores only sync status metadata (`lastSync`: timestamp, boolean flags indicating whether a cookie is present, and any error message). No cookie values are stored.
   - `chrome.storage.session` stores only an in-memory SHA-256 hash fingerprint (`lastFingerprint`) to avoid redundant local syncs.

## Data Sharing & Retention

Vein Sync does **not** sell, transfer, transmit, or disclose any user data to any external service or third party. You can remove stored cookies at any time by uninstalling the extension, clearing your browser cookies, or deleting `credentials.json` on your computer.

## Permissions Explained

- `cookies` + `host_permissions` (`https://*.pathofexile.com/*`, `https://*.pathofexile2.com/*`): read `POESESSID` and `cf_clearance` solely for the user's own PoE 2 trade requests.
- `nativeMessaging`: deliver those cookies locally to the `io.vein.sync` desktop companion host.
- `storage`: keep non-sensitive sync status (`local`) and a SHA-256 deduplication fingerprint (`session`).

## Source Code & Contact

Vein Sync is open source: <https://github.com/luxus/vein>  
Questions or issues: <https://github.com/luxus/vein/issues>
