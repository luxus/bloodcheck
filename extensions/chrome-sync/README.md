# Vein Sync (Chrome Extension)

Local-only Chrome Manifest V3 extension that syncs `POESESSID`, `cf_clearance`, and your browser `User-Agent` to `vein` via Chrome Native Messaging (`io.vein.sync`).

- Zero external servers
- Zero open TCP ports
- Cookies are stored privately under your OS state/config directory (`$XDG_STATE_HOME/vein/credentials.json` or `$HOME/.local/state/vein/credentials.json` with mode `0600` on Linux; `%APPDATA%\vein\credentials.json` on Windows)
- Auto-syncs on cookie changes (serialized in `background.js` to avoid races) and supports 1-click manual sync

## Setup

1. Starting `vein` automatically registers the Native Messaging host manifest:
   - **Windows:** writes `%APPDATA%\vein\io.vein.sync.json` and registers per-user `HKCU\Software\...\NativeMessagingHosts\io.vein.sync` keys for Chrome, Chromium, Edge, Brave, and Vivaldi (no admin required).
   - **Linux:** writes `io.vein.sync.json` into `~/.config/<browser>/NativeMessagingHosts/` for installed browsers.

   You can also register or refresh it manually via **Settings → PoE 2 Account → Enable Bridge** (or **Re-enable bridge**), or from the CLI:

   ```bash
   vein install-chrome-host
   ```

2. Open `chrome://extensions` in Chrome.
3. Enable **Developer mode**.
4. Click **Load unpacked** and select this `extensions/chrome-sync/` folder.
5. Sign in on `https://www.pathofexile.com/trade2`. The extension automatically syncs `POESESSID` and `cf_clearance` whenever they change, or click the toolbar icon and press **Sync now**.

## Build Helpers

From the repository root:

- `nix develop path:. -c just vein-chrome-sync` — builds the standalone native host (`blood/target/vein-chrome-sync`)
- `just chrome-store-zip` — packages `dist/vein-sync-chrome-web-store.zip` with the dev `"key"` and `README.md` stripped

Extension ID (pinned via `manifest.json` `"key"`, matching the Chrome Web Store listing): `lcnekehdhkmfnioohbhekggfigppkkej`.
