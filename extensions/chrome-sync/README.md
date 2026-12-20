# Bargain PoE 2 Sync (Chrome Extension)

Local-only Chrome Manifest V3 extension that syncs `POESESSID`, `cf_clearance`, and your browser `User-Agent` to `bargain_poe2` via Chrome Native Messaging (`io.bargain_poe2.sync`).

- Zero external servers
- Zero open TCP ports
- Cookies are stored with mode `0600` under `$XDG_STATE_HOME/bargain_poe2/credentials.json`
- Auto-syncs on cookie changes and supports 1-click manual sync

## Setup

1. Register the native host manifest:

   ```bash
   bargain_poe2 install-chrome-host
   ```

   This writes `io.bargain_poe2.sync.json` into `~/.config/google-chrome/NativeMessagingHosts/` (and Chromium/Brave if present).

2. Open `chrome://extensions` in Chrome.
3. Enable **Developer mode**.
4. Click **Load unpacked** and select this `extensions/chrome-sync/` folder.
5. Sign in on `https://www.pathofexile.com/trade2`. The extension automatically syncs `POESESSID` and `cf_clearance` whenever they change, or click the toolbar icon and press **Sync now**.

Extension ID (pinned via `manifest.json` `key`): `njojiklbnfmncafiljlmjdgdamanbmhf`.
