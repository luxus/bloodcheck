export interface ParsedMod {
  kind: string;
  tier: string;
  text: string;
  value: string;
  range: string;
  positive: boolean;
  preselected: boolean;
  fixed: boolean;
}

export interface ParsedItem {
  ok: boolean;
  item_class: string;
  rarity: string;
  name: string;
  base_type: string;
  ilvl: number;
  quality: number;
  sockets: number;
  req_lvl: number;
  waystone_tier: number;
  uses_remaining: number;
  stack_size: string;
  corrupted: boolean;
  mirrored: boolean;
  unidentified: boolean;
  can_toggle_magic: boolean;
  defences: {
    armour: number;
    evasion: number;
    energy_shield: number;
  };
  weapon: {
    pdps: number;
    edps: number;
    dps: number;
    aps: number;
    crit: number;
  };
  mods: ParsedMod[];
  trade_query: Record<string, unknown>;
}

interface VeinWasmExports {
  memory: WebAssembly.Memory;
  blood_alloc: (size: number, align: number) => number;
  blood_free: (ptr: number, size: number) => void;
  vein_web_cardiac_pulse: (elapsedMs: bigint) => number;
  vein_web_search_pulse: (elapsedMs: bigint) => number;
  vein_web_drips_step: (
    elapsedMs: bigint,
    cx: number,
    reduced: number,
    outPtr: number,
    outLen: number,
  ) => number;
  vein_web_fissure_step: (
    spanW: number,
    baseY: number,
    surgeU: number,
    pulse: number,
    fillFrac: number,
    jagAmp: number,
    seed: number,
    symmetric: number,
    outPtr: number,
    outLen: number,
  ) => number;
  vein_web_embers_step: (
    elapsedMs: bigint,
    beat: number,
    reduced: number,
    outPtr: number,
    outLen: number,
  ) => number;
  vein_web_button_drip: (
    animMs: bigint,
    spanW: number,
    primary: number,
    reduced: number,
    outPtr: number,
    outLen: number,
  ) => number;
  vein_web_parse_item: (
    outPtr: number,
    outLen: number,
    inPtr: number,
    inLen: number,
  ) => number;
}

export interface VeinWasmEngine {
  byteSize: number;
  cardiacPulse: (elapsedMs: number) => number;
  searchPulse: (elapsedMs: number) => number;
  dripsStep: (elapsedMs: number, cx: number, reduced: boolean) => Float32Array;
  fissureStep: (
    spanW: number,
    baseY: number,
    surgeU: number,
    pulse: number,
    fillFrac: number,
    jagAmp: number,
    seed: number,
    symmetric: boolean,
  ) => Float32Array;
  embersStep: (elapsedMs: number, beat: number, reduced: boolean) => Float32Array;
  buttonDrip: (
    animMs: number,
    spanW: number,
    primary: boolean,
    reduced: boolean,
  ) => Float32Array;
  parseItem: (clipboard: string) => { item: ParsedItem; parseMs: number };
}

const DRIPS_FLOATS = 32;
const FISSURE_FLOATS = 23 * 3;
const EMBERS_FLOATS = 18 * 8;
const BTN_DRIP_FLOATS = 6;
const TEXT_IN_CAP = 16384;
const TEXT_OUT_CAP = 32768;

export async function loadVeinWasm(url = "/vein-web.wasm"): Promise<VeinWasmEngine> {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`Failed to fetch ${url}: HTTP ${res.status}`);
  }
  const rawBytes = await res.arrayBuffer();
  const compiled = await WebAssembly.compile(rawBytes);
  if (WebAssembly.Module.imports(compiled).length !== 0) {
    throw new Error("vein-web.wasm unexpectedly declared host imports");
  }
  const instance = await WebAssembly.instantiate(compiled, {});
  const api = instance.exports as unknown as VeinWasmExports;

  const allocChecked = (size: number, align: number): number => {
    const ptr = api.blood_alloc(size, align) >>> 0;
    if (!ptr || ptr + size > api.memory.buffer.byteLength) {
      throw new Error(`WASM allocation failed (${size} bytes)`);
    }
    return ptr;
  };

  const dripsPtr = allocChecked(DRIPS_FLOATS * 4, 4);
  const fissurePtr = allocChecked(FISSURE_FLOATS * 4, 4);
  const embersPtr = allocChecked(EMBERS_FLOATS * 4, 4);
  const btnDripPtr = allocChecked(BTN_DRIP_FLOATS * 4, 4);
  const textInPtr = allocChecked(TEXT_IN_CAP, 1);
  const textOutPtr = allocChecked(TEXT_OUT_CAP, 1);

  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  const dripsOut = new Float32Array(DRIPS_FLOATS);
  const fissureOut = new Float32Array(FISSURE_FLOATS);
  const embersOut = new Float32Array(EMBERS_FLOATS);
  const btnDripOut = new Float32Array(BTN_DRIP_FLOATS);

  return {
    byteSize: rawBytes.byteLength,

    cardiacPulse(elapsedMs: number): number {
      return api.vein_web_cardiac_pulse(BigInt(Math.max(0, Math.floor(elapsedMs))));
    },

    searchPulse(elapsedMs: number): number {
      return api.vein_web_search_pulse(BigInt(Math.max(0, Math.floor(elapsedMs))));
    },

    dripsStep(elapsedMs: number, cx: number, reduced: boolean): Float32Array {
      const n = api.vein_web_drips_step(
        BigInt(Math.max(0, Math.floor(elapsedMs))),
        cx,
        reduced ? 1 : 0,
        dripsPtr,
        DRIPS_FLOATS,
      );
      if (n === DRIPS_FLOATS) {
        dripsOut.set(new Float32Array(api.memory.buffer, dripsPtr, n));
      } else {
        dripsOut.fill(0);
      }
      return dripsOut;
    },

    fissureStep(
      spanW: number,
      baseY: number,
      surgeU: number,
      pulse: number,
      fillFrac: number,
      jagAmp: number,
      seed: number,
      symmetric: boolean,
    ): Float32Array {
      const n = api.vein_web_fissure_step(
        spanW,
        baseY,
        surgeU,
        pulse,
        fillFrac,
        jagAmp,
        seed >>> 0,
        symmetric ? 1 : 0,
        fissurePtr,
        FISSURE_FLOATS,
      );
      if (n > 0) {
        fissureOut.set(new Float32Array(api.memory.buffer, fissurePtr, n));
      }
      return fissureOut;
    },

    embersStep(elapsedMs: number, beat: number, reduced: boolean): Float32Array {
      const n = api.vein_web_embers_step(
        BigInt(Math.max(0, Math.floor(elapsedMs))),
        beat,
        reduced ? 1 : 0,
        embersPtr,
        EMBERS_FLOATS,
      );
      if (n === EMBERS_FLOATS) {
        embersOut.set(new Float32Array(api.memory.buffer, embersPtr, n));
      } else {
        embersOut.fill(0);
      }
      return embersOut;
    },

    buttonDrip(
      animMs: number,
      spanW: number,
      primary: boolean,
      reduced: boolean,
    ): Float32Array {
      const n = api.vein_web_button_drip(
        BigInt(Math.max(0, Math.floor(animMs))),
        spanW,
        primary ? 1 : 0,
        reduced ? 1 : 0,
        btnDripPtr,
        BTN_DRIP_FLOATS,
      );
      if (n > 0) {
        btnDripOut.set(new Float32Array(api.memory.buffer, btnDripPtr, n));
      }
      return btnDripOut;
    },

    parseItem(clipboard: string): { item: ParsedItem; parseMs: number } {
      const t0 = performance.now();
      const encoded = encoder.encode(clipboard);
      let len = Math.min(encoded.byteLength, TEXT_IN_CAP);
      if (len < encoded.byteLength) {
        // Avoid splitting a multi-byte UTF-8 sequence when clamping to TEXT_IN_CAP.
        while (len > 0 && ((encoded[len] ?? 0) & 0xc0) === 0x80) {
          len -= 1;
        }
      }
      new Uint8Array(api.memory.buffer, textInPtr, len).set(encoded.subarray(0, len));
      const outLen = api.vein_web_parse_item(textOutPtr, TEXT_OUT_CAP, textInPtr, len) >>> 0;
      const parseMs = Math.max(0.01, performance.now() - t0);
      if (outLen === 0 || outLen > TEXT_OUT_CAP) {
        throw new Error("WASM parser output buffer overflow or empty result");
      }
      const rawJson = decoder.decode(new Uint8Array(api.memory.buffer, textOutPtr, outLen));
      const item = JSON.parse(rawJson) as ParsedItem;
      return { item, parseMs };
    },
  };
}
