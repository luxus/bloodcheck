export interface UiWebWakeup {
  kind: 'idle' | 'now' | 'at'
  deadline?: number
}

export interface UiWebFrame {
  abi: number
  quit: boolean
  ring: boolean
  modal: boolean
  wakeup: UiWebWakeup
  focus: bigint
  focusRev: bigint
  focusValue: string | null
  count: number
  triCount: number
  iconCount: number
  glyphCount: number
  strokeCount: number
  imageCount: number
  clipCount: number
  textBytes: number
  nameBytes: number
  memoryBytes: number
  quads: Uint8Array
  tris: Uint8Array
  icons: Uint8Array
  glyphs: Uint8Array
  strokes: Uint8Array
  images: Uint8Array
  clips: Uint8Array
  text: Uint8Array
  names: Uint8Array
  runBytes: Uint8Array
  runs: unknown[]
  controls: Array<{
    id: bigint
    role: number
    flags: number
    overlay: boolean
    posInSet: number
    setSize: number
    value: string
    name: string
    rect: Float32Array
  }>
  surfaces: unknown[]
  pointerFocus?: boolean
}

export interface UiWebWindow {
  readonly dead: boolean
  loadPreset(presetId: number): boolean
  setScreen(screenId: number): boolean
  parseText(text: string): boolean
  loadEconomyJson(jsonText: string): boolean
  readIconSlots(): Array<{ slot: number; url: string }>
  takeOpenUrl(): string | null
  edit(now: number, id: bigint, command: number, anchor: number, caret: number, data?: string, basis?: bigint): boolean
  step(now: number, kind?: number, mods?: number, a?: number, b?: number): UiWebFrame
  close(): void
}

export declare function openWindow(
  bytes: ArrayBuffer | Uint8Array,
  width: number,
  height: number,
  reduced: boolean,
): Promise<UiWebWindow>
