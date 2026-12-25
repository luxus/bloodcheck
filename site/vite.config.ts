import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig } from "vite";
import { cloudflare } from "@cloudflare/vite-plugin";

function fileHash(relPath: string): string {
  try {
    const buf = readFileSync(resolve(__dirname, relPath));
    return createHash("sha256").update(buf).digest("hex").slice(0, 10);
  } catch {
    return "dev";
  }
}

export default defineConfig({
  plugins: [cloudflare()],
  define: {
    __VEIN_WEB_HASH__: JSON.stringify(fileHash("public/vein-web.wasm")),
    __VEIN_UI_HASH__: JSON.stringify(fileHash("public/vein-ui.wasm")),
    __VEIN_ECON_HASH__: JSON.stringify(fileHash("public/economy-snapshot.json")),
    __VEIN_STATS_HASH__: JSON.stringify(fileHash("public/data/trade2_stats.json")),
  },
});
