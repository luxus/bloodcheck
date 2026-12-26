# Chrome Web Store Listing — Vein Sync

Copy-paste reference for the Chrome Web Store Developer Console.

## Store Listing

- **Extension ID:** `lcnekehdhkmfnioohbhekggfigppkkej` (pinned via `extensions/chrome-sync/manifest.json` `"key"` for unpacked dev installs; stripped by `just chrome-store-zip` for store upload)
- **Store URL (once approved):** `https://chromewebstore.google.com/detail/vein-sync/lcnekehdhkmfnioohbhekggfigppkkej`
- **Name:** `Vein Sync`
- **Extension Version:** `0.1.0` (`extensions/chrome-sync/manifest.json`, companion to desktop `vein v0.8.1`)
- **Summary (131 / 132 chars):**
  `Syncs Path of Exile 2 session cookies locally to the Vein desktop price checker via Chrome Native Messaging. 100% local, zero servers.`
- **Category:** `Tools` (or `Workflow & Planning`)
- **Language:** `English`
- **Homepage URL:** `https://github.com/luxus/vein`
- **Support URL:** `https://github.com/luxus/vein/issues`
- **Privacy Policy URL:** `https://github.com/luxus/vein/blob/main/docs/privacy.md`

### Detailed Description

```text
Vein Sync is the official companion extension for vein — a fast, native, open-source Path of Exile 2 price checker for Linux and Windows.

Instead of manually copying cURL headers from DevTools every time your session expires, Vein Sync automatically forwards your Path of Exile 2 session cookies directly to your local vein desktop app using Chrome Native Messaging (io.vein.sync).

Features:
- Automatic sync whenever POESESSID or cf_clearance changes (serialized to prevent races)
- One-click manual sync and quick link to Path of Exile 2 Trade
- Live status indicators for POESESSID, cf_clearance, and the local vein host
- Deduplicates unchanged cookies in memory using a SHA-256 fingerprint

Privacy & Security:
- 100% local-only — zero external servers, zero open TCP ports, zero telemetry
- Host permissions restricted strictly to pathofexile.com and pathofexile2.com
- No plaintext cookies are stored in extension storage
- Credentials are written locally with restricted per-user permissions (mode 0600 on Linux)
- Fully open source: https://github.com/luxus/vein

Requires the vein desktop application:
https://github.com/luxus/vein/releases
```

## Store Assets

Generated locally under `dist/` (24-bit RGB PNG, no alpha channel):

- `dist/vein-sync-chrome-web-store.zip` (built via `just chrome-store-zip`, `"key"` and `README.md` stripped)
- `dist/cws-screenshot-1280x800.png` (`1280×800`, RGB PNG)
- `dist/cws-promo-440x280.png` (`440×280`, RGB PNG)
- Store icon: `extensions/chrome-sync/icons/icon128.png` (`128×128`)

## Privacy Practices Tab

- **Single purpose:**
  `Sync Path of Exile 2 session cookies locally to the user's Vein desktop price checker application via Chrome Native Messaging.`
- **`cookies` permission justification:**
  `Reads POESESSID and cf_clearance cookies exclusively on pathofexile.com and pathofexile2.com so the user's local Vein desktop app can authenticate their own Path of Exile 2 trade requests (e.g. hideout travel).`
- **`nativeMessaging` permission justification:**
  `Transfers the session cookies locally over stdio to the companion native host (io.vein.sync) installed by the open-source Vein desktop application. No network servers or TCP ports are used.`
- **`storage` permission justification:**
  `Stores non-sensitive sync status metadata (timestamp and boolean presence flags) in chrome.storage.local and an in-memory SHA-256 deduplication fingerprint in chrome.storage.session. No plaintext cookie values are persisted in extension storage.`
- **Host permissions justification:**
  `Restricted strictly to https://*.pathofexile.com/* and https://*.pathofexile2.com/* so the extension only monitors Path of Exile session cookies.`
- **Remote code:** `No, I am not using remote code.`
- **Data usage checkboxes:**
  - Check **Authentication information** (cookies are read and passed solely locally to the user's own desktop app).
  - Certify all three Limited Use statements (not sold, not used outside single purpose, not used for creditworthiness/lending).

## Reviewer Notes

```text
Vein Sync is a local-only companion extension for the open-source desktop app "vein" (https://github.com/luxus/vein, releases at https://github.com/luxus/vein/releases).

On a machine without the desktop companion installed, the popup will show "host error" / "Specified native messaging host not found" when checking io.vein.sync — this is expected because the extension communicates exclusively with the local desktop app over Chrome Native Messaging and makes zero external network requests.

To inspect the full source code (both the extension and the native host):
- Extension: https://github.com/luxus/vein/tree/main/extensions/chrome-sync
- Native host: https://github.com/luxus/vein/tree/main/blood/vein_chrome_sync
```
