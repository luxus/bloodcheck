# Vein Sync (Chrome Extension)

Local-only Chrome Manifest V3 extension that syncs `POESESSID`, `cf_clearance`, and your browser `User-Agent` to `vein` via Chrome Native Messaging (`io.vein.sync`).

- Zero external servers
- Zero open TCP ports
- Cookies are stored privately under your OS state/config directory (`$XDG_STATE_HOME/vein/credentials.json` with mode `0600` on Unix, `%APPDATA%\vein\credentials.json` on Windows)
- Auto-syncs on cookie changes and supports 1-click manual sync

## Setup

1. Starting `vein` automatically registers the Native Messaging host manifest:
   - **Windows:** writes `%APPDATA%\vein\io.vein.sync.json` and registers per-user `HKCU\Software\...\NativeMessagingHosts\io.vein.sync` keys for Chrome, Chromium, Edge, Brave, and Vivaldi (no admin required).
   - **Linux:** writes `io.vein.sync.json` into `~/.config/<browser>/NativeMessagingHosts/` for installed browsers.

   You can also register or refresh it manually via **Settings → Account → Register Chrome Host** or:

   ```bash
   vein install-chrome-host
   ```

2. Open `chrome://extensions` in Chrome.
3. Enable **Developer mode**.
4. Click **Load unpacked** and select this `extensions/chrome-sync/` folder.
5. Sign in on `https://www.pathofexile.com/trade2`. The extension automatically syncs `POESESSID` and `cf_clearance` whenever they change, or click the toolbar icon and press **Sync now**.

Extension ID (pinned via `manifest.json` `key`, matching the Chrome Web Store listing): `lcnekehdhkmfnioohbhekggfigppkkej`.
