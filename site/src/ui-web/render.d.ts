import type { UiWebFrame } from './window.js'

export type UiWebDrawFn = (
  frame: UiWebFrame,
  w: number,
  h: number,
  scale: number,
  targets?: {
    baseInk?: CanvasRenderingContext2D | null
    overlayInk?: CanvasRenderingContext2D | null
    showShapes?: boolean
    showLabels?: boolean
  } | null,
) => boolean

export declare function renderer(
  back: HTMLCanvasElement,
  fail: (err: unknown) => void,
  overlay?: HTMLCanvasElement | null,
): Promise<[string, UiWebDrawFn, () => void]>
