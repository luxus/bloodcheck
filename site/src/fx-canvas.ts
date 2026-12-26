import type { VeinWasmEngine } from "./wasm";

const SPLASH_W = 300;
const SPLASH_H = 340;
const LOGO_SIZE = 104;
const LOGO_X = (SPLASH_W - LOGO_SIZE) * 0.5;
const LOGO_Y = 62;
const LOGO_CY = LOGO_Y + LOGO_SIZE * 0.5;

function prefersReducedMotion(): boolean {
  return window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
}

function drawRoundedSquircle(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  radius: number,
): void {
  const r = Math.min(radius, size * 0.5);
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.lineTo(x + size - r, y);
  ctx.quadraticCurveTo(x + size, y, x + size, y + r);
  ctx.lineTo(x + size, y + size - r);
  ctx.quadraticCurveTo(x + size, y + size, x + size - r, y + size);
  ctx.lineTo(x + r, y + size);
  ctx.quadraticCurveTo(x, y + size, x, y + size - r);
  ctx.lineTo(x, y + r);
  ctx.quadraticCurveTo(x, y, x + r, y);
  ctx.closePath();
}

function fillBloodGradient(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  r: number,
  alpha: number,
): CanvasGradient {
  const g = ctx.createRadialGradient(
    cx - r * 0.30,
    cy - r * 0.25,
    Math.max(0.2, r * 0.14),
    cx,
    cy,
    Math.max(0.8, r * 1.18),
  );
  g.addColorStop(0, `rgba(184, 18, 32, ${(alpha * 0.98).toFixed(3)})`);
  g.addColorStop(0.42, `rgba(92, 3, 9, ${(alpha * 0.99).toFixed(3)})`);
  g.addColorStop(1, `rgba(30, 1, 4, ${(alpha * 0.95).toFixed(3)})`);
  return g;
}

function drawCoalescingDrip(
  ctx: CanvasRenderingContext2D,
  ax: number,
  ay: number,
  beadY: number,
  beadR: number,
  neckW: number,
  neckActive: number,
  alpha: number,
): void {
  if (alpha <= 0.01 || beadR <= 0.4) return;
  const grad = fillBloodGradient(ctx, ax, beadY, beadR, alpha);
  ctx.fillStyle = grad;
  ctx.beginPath();
  if (neckActive > 0.05 && beadY - ay > beadR * 0.35) {
    const rootW = Math.max(beadR * 1.25, neckW * 2.0 + 1.8);
    const waistW = Math.max(0.32, neckW * (0.45 + 0.55 * neckActive));
    const midY = ay + (beadY - ay) * 0.46;
    ctx.moveTo(ax - rootW, ay - 0.6);
    ctx.bezierCurveTo(ax - waistW * 1.2, ay + 2.2, ax - waistW, midY, ax - beadR * 0.94, beadY - beadR * 0.18);
    ctx.arc(ax, beadY, beadR, Math.PI * 1.06, -Math.PI * 0.06, true);
    ctx.bezierCurveTo(ax + waistW, midY, ax + waistW * 1.2, ay + 2.2, ax + rootW, ay - 0.6);
    ctx.quadraticCurveTo(ax, ay + 0.9, ax - rootW, ay - 0.6);
  } else {
    ctx.arc(ax, beadY, beadR, 0, Math.PI * 2);
  }
  ctx.closePath();
  ctx.fill();

  // Crisp curved upper-left wet specular highlight
  ctx.strokeStyle = `rgba(255, 198, 204, ${(alpha * 0.62).toFixed(3)})`;
  ctx.lineWidth = Math.max(0.55, beadR * 0.18);
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.arc(ax, beadY, beadR * 0.64, Math.PI * 1.12, Math.PI * 1.48, false);
  ctx.stroke();
}

function edgeProfileY(dx: number): number {
  const nd = Math.min(1, Math.abs(dx) / 36);
  return 164.0 + (1 - nd * nd) * 1.8;
}

function drawEdgeBead(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  r: number,
  alpha: number,
): void {
  if (alpha <= 0.02 || r <= 0.25) return;
  ctx.fillStyle = fillBloodGradient(ctx, x, y + r * 0.12, r * 1.12, alpha);
  ctx.beginPath();
  // Slightly flattened against the underside of the stone rim
  ctx.moveTo(x - r * 1.12, y - r * 0.42);
  ctx.quadraticCurveTo(x, y - r * 0.28, x + r * 1.12, y - r * 0.42);
  ctx.bezierCurveTo(x + r * 1.08, y + r * 0.92, x - r * 1.08, y + r * 0.92, x - r * 1.12, y - r * 0.42);
  ctx.closePath();
  ctx.fill();

  ctx.strokeStyle = `rgba(255, 198, 204, ${(alpha * 0.58).toFixed(3)})`;
  ctx.lineWidth = Math.max(0.45, r * 0.20);
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.arc(x, y + r * 0.08, r * 0.56, Math.PI * 1.14, Math.PI * 1.48, false);
  ctx.stroke();
}

function drawCoalescingBridge(
  ctx: CanvasRenderingContext2D,
  fx: number,
  fy: number,
  fr: number,
  ax: number,
  ay: number,
  ar: number,
  alpha: number,
): void {
  const dir = fx < ax ? 1 : -1;
  const x0 = fx + dir * fr * 0.55;
  const x1 = ax - dir * ar * 0.55;
  const midX = (x0 + x1) * 0.5;
  const thick = Math.max(0.7, Math.min(fr, ar) * 0.52);
  ctx.fillStyle = `rgba(98, 4, 10, ${(alpha * 0.88).toFixed(3)})`;
  ctx.beginPath();
  ctx.moveTo(x0, fy - fr * 0.45);
  ctx.quadraticCurveTo(midX, (fy + ay) * 0.5 - thick * 0.35, x1, ay - ar * 0.5);
  ctx.lineTo(x1, ay + ar * 0.42);
  ctx.quadraticCurveTo(midX, (fy + ay) * 0.5 + thick * 0.65, x0, fy + fr * 0.48);
  ctx.closePath();
  ctx.fill();
}

function drawFallingTeardrop(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  r: number,
  elong: number,
  alpha: number,
): void {
  if (alpha <= 0.01 || r <= 0.4) return;
  const topY = y - r * (1.25 + elong * 0.92);
  ctx.fillStyle = fillBloodGradient(ctx, x, y + r * 0.12, r * 1.15, alpha);
  ctx.beginPath();
  ctx.moveTo(x, topY);
  ctx.bezierCurveTo(
    x + r * 0.24,
    topY + (y - topY) * 0.36,
    x + r * 1.12,
    y - r * 0.56,
    x + r,
    y + r * 0.05,
  );
  ctx.bezierCurveTo(
    x + r * 0.92,
    y + r * 1.06,
    x - r * 0.92,
    y + r * 1.06,
    x - r,
    y + r * 0.05,
  );
  ctx.bezierCurveTo(
    x - r * 1.12,
    y - r * 0.56,
    x - r * 0.24,
    topY + (y - topY) * 0.36,
    x,
    topY,
  );
  ctx.closePath();
  ctx.fill();

  // Delicate curved glossy specular highlight on lower-left belly
  ctx.strokeStyle = `rgba(255, 206, 210, ${(alpha * 0.66).toFixed(3)})`;
  ctx.lineWidth = Math.max(0.55, r * 0.19);
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.arc(x, y, r * 0.62, Math.PI * 1.05, Math.PI * 1.44, false);
  ctx.stroke();
}

const ASH_SHAPES: ReadonlyArray<ReadonlyArray<readonly [number, number]>> = [
  [[-1.0, -0.25], [-0.25, -0.78], [0.82, -0.35], [1.0, 0.32], [-0.3, 0.68]],
  [[-0.95, 0.15], [-0.5, -0.68], [0.55, -0.60], [0.95, 0.12], [0.08, 0.72]],
  [[-0.85, -0.45], [0.22, -0.72], [1.02, -0.08], [0.46, 0.68], [-0.72, 0.42]],
];

function drawAshFlake(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  rot: number,
  tumble: number,
  heat: number,
  variant: number,
  alpha: number,
): void {
  if (alpha <= 0.02 || size <= 0.3) return;
  const shape = ASH_SHAPES[Math.abs(Math.round(variant)) % ASH_SHAPES.length] ?? ASH_SHAPES[0]!;
  const absT = Math.abs(tumble);
  const flipY = Math.max(0.22, absT);

  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(rot);
  ctx.scale(1, flipY);

  // Faint golden glow only on hotter volcanic cinders
  if (heat > 0.72) {
    const glowR = size * 2.2;
    const g = ctx.createRadialGradient(0, 0, size * 0.2, 0, 0, glowR);
    g.addColorStop(0, `rgba(242, 184, 72, ${((heat - 0.72) * 0.95 * alpha).toFixed(3)})`);
    g.addColorStop(1, "rgba(242, 184, 72, 0)");
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.arc(0, 0, glowR, 0, Math.PI * 2);
    ctx.fill();
  }

  ctx.beginPath();
  for (let i = 0; i < shape.length; i++) {
    const pt = shape[i]!;
    if (i === 0) ctx.moveTo(pt[0] * size, pt[1] * size);
    else ctx.lineTo(pt[0] * size, pt[1] * size);
  }
  ctx.closePath();

  // Dark charred soot/obsidian base
  ctx.fillStyle = heat > 0.30
    ? `rgba(36, 29, 27, ${(alpha * 0.94).toFixed(3)})`
    : `rgba(18, 14, 15, ${(alpha * 0.92).toFixed(3)})`;
  ctx.fill();

  if (heat > 0.30) {
    const lg = ctx.createLinearGradient(-size, -size * 0.4, size, size * 0.4);
    lg.addColorStop(0, "rgba(20, 15, 14, 0)");
    lg.addColorStop(0.45, `rgba(232, 174, 72, ${((heat - 0.15) * 0.78 * alpha).toFixed(3)})`);
    lg.addColorStop(1, `rgba(255, 226, 146, ${(heat * 0.95 * alpha).toFixed(3)})`);
    ctx.fillStyle = lg;
    ctx.fill();
  } else {
    ctx.strokeStyle = `rgba(160, 122, 68, ${(alpha * 0.28 * absT).toFixed(3)})`;
    ctx.lineWidth = 0.55;
    ctx.stroke();
  }
  ctx.restore();
}

function buildRedFissureGlowMask(img: HTMLImageElement): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = img.naturalWidth;
  c.height = img.naturalHeight;
  const ctx = c.getContext("2d");
  if (!ctx) return c;
  ctx.drawImage(img, 0, 0);
  const data = ctx.getImageData(0, 0, c.width, c.height);
  const px = data.data;
  for (let i = 0; i < px.length; i += 4) {
    const r = px[i] ?? 0;
    const g = px[i + 1] ?? 0;
    const b = px[i + 2] ?? 0;
    const excess = r - Math.max(g, b);
    if (excess > 24) {
      const strength = Math.min(1, (excess - 24) / 140);
      px[i] = Math.min(255, Math.round(r * 1.18 + 30));
      px[i + 1] = Math.min(255, Math.round(g * 0.35 + strength * 40));
      px[i + 2] = Math.min(255, Math.round(b * 0.28 + strength * 30));
      px[i + 3] = Math.round(strength * 255);
    } else {
      px[i + 3] = 0;
    }
  }
  ctx.putImageData(data, 0, 0);
  return c;
}

export function mountHeroSplash(
  canvas: HTMLCanvasElement,
  wasm: VeinWasmEngine,
): () => void {
  const ctx = canvas.getContext("2d");
  if (!ctx) return () => {};

  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = SPLASH_W * dpr;
  canvas.height = SPLASH_H * dpr;
  canvas.style.width = `${SPLASH_W}px`;
  canvas.style.height = `${SPLASH_H}px`;

  const logoImg = new Image();
  let glowMask: HTMLCanvasElement | null = null;
  let logoReady = false;
  let visible = true;
  let raf = 0;
  let disposed = false;
  const start = performance.now();

  const schedule = () => {
    if (!disposed && !raf && visible && !document.hidden) {
      raf = requestAnimationFrame(render);
    }
  };

  logoImg.onload = () => {
    if (disposed) return;
    glowMask = buildRedFissureGlowMask(logoImg);
    logoReady = true;
    schedule();
  };
  logoImg.src = "/vein-logo.png";

  const render = (now: number) => {
    raf = 0;
    if (!visible || document.hidden) return;
    const reduced = prefersReducedMotion();
    const elapsedMs = now - start;
    const beat = reduced ? 0.30 : wasm.cardiacPulse(elapsedMs);
    const slowBreath = reduced ? 0.35 : 0.5 - 0.5 * Math.cos((elapsedMs / 3400) * Math.PI * 2);
    const smoothPulse = reduced ? 0.32 : beat * 0.6 + slowBreath * 0.4;
    const cx = SPLASH_W * 0.5;

    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, SPLASH_W, SPLASH_H);

    // 1. Soft atmospheric crimson glow behind the obsidian stone
    const breathe = 1 + smoothPulse * 0.06;
    const grad = ctx.createRadialGradient(cx, LOGO_CY, 10, cx, LOGO_CY, 96 * breathe);
    grad.addColorStop(0, `rgba(145, 10, 18, ${(0.22 + smoothPulse * 0.14).toFixed(3)})`);
    grad.addColorStop(0.55, `rgba(70, 4, 10, ${(0.14 + smoothPulse * 0.06).toFixed(3)})`);
    grad.addColorStop(1, "rgba(22, 1, 3, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.arc(cx, LOGO_CY, 102 * breathe, 0, Math.PI * 2);
    ctx.fill();

    // 2. Subtle curved wet crimson film hugging the bottom stone edge
    ctx.lineCap = "round";
    ctx.strokeStyle = "rgba(30, 1, 4, 0.58)";
    ctx.lineWidth = 2.0;
    ctx.beginPath();
    ctx.moveTo(cx - 34, edgeProfileY(-35));
    ctx.quadraticCurveTo(cx + 1, 167.2, cx + 34, edgeProfileY(33));
    ctx.stroke();

    ctx.strokeStyle = "rgba(92, 4, 10, 0.72)";
    ctx.lineWidth = 1.05;
    ctx.beginPath();
    ctx.moveTo(cx - 33, edgeProfileY(-34));
    ctx.quadraticCurveTo(cx + 1, 167.0, cx + 33, edgeProfileY(32));
    ctx.stroke();

    // 3. Four staggered edge droplets sliding downhill & coalescing into 1 central drop
    const drips = wasm.dripsStep(elapsedMs, cx, reduced);
    const ax = drips[0] ?? cx + 1;
    const ay = drips[1] ?? 165.8;
    const beadY = drips[2] ?? 166.5;
    const beadR = drips[3] ?? 1.5;
    const neckW = drips[4] ?? 0;
    const neckActive = drips[5] ?? 0;

    for (let f = 0; f < 4; f++) {
      const fBase = 12 + f * 5;
      const fx = drips[fBase] ?? ax;
      const fy = drips[fBase + 1] ?? ay;
      const fr = drips[fBase + 2] ?? 0;
      const fa = drips[fBase + 3] ?? 0;
      const startX = drips[fBase + 4] ?? fx;
      if (fa > 0.02 && fr > 0.25) {
        // Faint wet smear trail behind the sliding droplet
        if (Math.abs(fx - startX) > 1.5) {
          ctx.strokeStyle = `rgba(110, 6, 12, ${(fa * 0.44).toFixed(3)})`;
          ctx.lineWidth = Math.max(0.7, fr * 0.52);
          ctx.beginPath();
          ctx.moveTo(startX, edgeProfileY(startX - ax) + 0.25);
          ctx.quadraticCurveTo(
            (startX + fx) * 0.5,
            edgeProfileY((startX + fx) * 0.5 - ax) + 0.35,
            fx,
            fy - 0.1,
          );
          ctx.stroke();
        }
        // Liquid meniscus bridge pulling into the central drop right before merge
        const dist = Math.abs(fx - ax);
        if (dist < beadR + fr + 4.5 && fa > 0.12) {
          drawCoalescingBridge(ctx, fx, fy, fr, ax, Math.min(beadY, ay + beadR * 0.55), beadR, fa);
        }
        drawEdgeBead(ctx, fx, fy, fr, fa);
      }
    }

    drawCoalescingDrip(ctx, ax, ay, beadY, beadR, neckW, neckActive, 1);

    if ((drips[6] ?? 0) > 0.5) {
      drawFallingTeardrop(
        ctx,
        drips[7] ?? ax,
        drips[8] ?? ay + 25.8,
        drips[9] ?? 4.5,
        drips[10] ?? 1.4,
        drips[11] ?? 0,
      );
    }

    // 4. Centered obsidian emblem with quiet dark rim and organic inner V-fissure pulse
    const entryT = reduced ? 1 : Math.min(1, elapsedMs / 480);
    const easedEntry = 1 - Math.pow(1 - entryT, 3);
    const logoScale = 0.90 + 0.10 * easedEntry;

    ctx.save();
    ctx.translate(cx, LOGO_CY);
    ctx.scale(logoScale, logoScale);
    ctx.translate(-cx, -LOGO_CY);

    drawRoundedSquircle(ctx, LOGO_X, LOGO_Y, LOGO_SIZE, 22);
    ctx.save();
    ctx.clip();
    ctx.fillStyle = "#0B0608";
    ctx.fillRect(LOGO_X, LOGO_Y, LOGO_SIZE, LOGO_SIZE);
    if (logoReady) {
      ctx.drawImage(logoImg, LOGO_X, LOGO_Y, LOGO_SIZE, LOGO_SIZE);
      if (glowMask) {
        const vPulseAlpha = reduced ? 0.14 : 0.08 + slowBreath * 0.18 + beat * 0.36;
        ctx.save();
        ctx.globalCompositeOperation = "screen";
        ctx.globalAlpha = vPulseAlpha;
        ctx.drawImage(glowMask, LOGO_X, LOGO_Y, LOGO_SIZE, LOGO_SIZE);
        ctx.restore();
      }
    }
    ctx.restore();

    // Whisper-subtle static dark obsidian edge (no bright flashing red outline)
    drawRoundedSquircle(ctx, LOGO_X, LOGO_Y, LOGO_SIZE, 22);
    ctx.strokeStyle = "rgba(28, 16, 18, 0.36)";
    ctx.lineWidth = 0.75;
    ctx.stroke();
    ctx.restore();

    // 5. Floating tracked V E I N wordmark
    ctx.font = '600 11.5px "Space Grotesk", "Inter", sans-serif';
    ctx.fillStyle = "rgba(242, 214, 218, 0.88)";
    ctx.textAlign = "center";
    ctx.textBaseline = "top";
    ctx.fillText("V  E  I  N", cx, 24);

    // 6. Eighteen detailed tumbling gold/black volcanic ash flakes driven by Blood-WASM
    const flakes = wasm.embersStep(elapsedMs, beat, reduced);
    for (let i = 0; i < 18; i++) {
      const fBase = i * 8;
      drawAshFlake(
        ctx,
        flakes[fBase] ?? 0,
        flakes[fBase + 1] ?? 0,
        flakes[fBase + 2] ?? 2.2,
        flakes[fBase + 3] ?? 0,
        flakes[fBase + 4] ?? 1,
        flakes[fBase + 5] ?? 0,
        flakes[fBase + 6] ?? 0,
        flakes[fBase + 7] ?? 0,
      );
    }

    ctx.restore();
    if (!reduced) {
      raf = requestAnimationFrame(render);
    }
  };

  const io = new IntersectionObserver((entries) => {
    visible = Boolean(entries[0]?.isIntersecting);
    if (visible) schedule();
  });
  io.observe(canvas);
  const onVis = () => {
    if (!document.hidden) schedule();
  };
  document.addEventListener("visibilitychange", onVis);
  schedule();

  return () => {
    disposed = true;
    cancelAnimationFrame(raf);
    io.disconnect();
    document.removeEventListener("visibilitychange", onVis);
  };
}

export interface FissureController {
  startSearching: () => void;
  stopSearching: () => void;
  triggerRefreshBurst: () => void;
  destroy: () => void;
}

export function mountFissureLine(
  canvas: HTMLCanvasElement,
  wasm: VeinWasmEngine,
): FissureController {
  const ctx = canvas.getContext("2d");
  let searching = false;
  let searchStart = 0;
  let burstStart = 0;
  let raf = 0;

  let lastW = 0;
  let lastH = 0;
  let lastDpr = 0;

  const resize = () => {
    const rect = canvas.getBoundingClientRect();
    const w = Math.max(200, Math.floor(rect.width || 600));
    const h = 24;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    if (w !== lastW || h !== lastH || dpr !== lastDpr) {
      lastW = w;
      lastH = h;
      lastDpr = dpr;
      canvas.width = w * dpr;
      canvas.height = h * dpr;
      canvas.style.height = `${h}px`;
    }
    return { w, h, dpr };
  };

  const drawFrame = (now: number) => {
    raf = 0;
    if (!ctx) return;
    const { w, h, dpr } = resize();
    const reduced = prefersReducedMotion();

    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const burstElapsed = burstStart > 0 ? now - burstStart : 9999;
    const burstActive = burstStart > 0 && burstElapsed < 650;
    if (!burstActive && burstStart > 0) burstStart = 0;

    if (searching || burstActive) {
      const symmetric = burstActive;
      const surgeU = burstActive
        ? burstElapsed / 650
        : (((now - searchStart) % 1350) / 1350);
      const pulse = burstActive
        ? 1 - surgeU
        : reduced
          ? 0.45
          : wasm.searchPulse(now - searchStart);
      const alpha = burstActive ? Math.min(1, (1 - surgeU) * 1.45) : 0.94;
      const pts = wasm.fissureStep(
        w,
        h * 0.5,
        surgeU,
        pulse,
        1.0,
        burstActive ? 2.8 : 2.1,
        burstActive ? 911 : 733,
        symmetric,
      );

      // Soft volcanic ember halo
      ctx.lineCap = "round";
      for (let i = 1; i < 23; i++) {
        const p0 = (i - 1) * 3;
        const p1 = i * 3;
        const heat = ((pts[p0 + 2] ?? 0) + (pts[p1 + 2] ?? 0)) * 0.5;
        ctx.strokeStyle = `rgba(224, 20, 30, ${(alpha * (0.24 + heat * 0.48)).toFixed(3)})`;
        ctx.lineWidth = 6 + heat * 8;
        ctx.beginPath();
        ctx.moveTo(pts[p0] ?? 0, pts[p0 + 1] ?? 12);
        ctx.lineTo(pts[p1] ?? 0, pts[p1 + 1] ?? 12);
        ctx.stroke();
      }

      // Molten crimson fissure body
      for (let i = 1; i < 23; i++) {
        const p0 = (i - 1) * 3;
        const p1 = i * 3;
        const heat = ((pts[p0 + 2] ?? 0) + (pts[p1 + 2] ?? 0)) * 0.5;
        ctx.strokeStyle = `rgba(245, 29, 34, ${(alpha * (0.65 + heat * 0.35)).toFixed(3)})`;
        ctx.lineWidth = 2.0 + heat * 1.5;
        ctx.beginPath();
        ctx.moveTo(pts[p0] ?? 0, pts[p0 + 1] ?? 12);
        ctx.lineTo(pts[p1] ?? 0, pts[p1 + 1] ?? 12);
        ctx.stroke();
      }

      // Incandescent white-pink molten filament core
      for (let i = 1; i < 23; i++) {
        const p0 = (i - 1) * 3;
        const p1 = i * 3;
        const heat = ((pts[p0 + 2] ?? 0) + (pts[p1 + 2] ?? 0)) * 0.5;
        ctx.strokeStyle = `rgba(255, ${Math.round(130 + heat * 100)}, ${Math.round(115 + heat * 105)}, ${(alpha * (0.5 + heat * 0.5)).toFixed(3)})`;
        ctx.lineWidth = 0.8 + heat * 1.05;
        ctx.beginPath();
        ctx.moveTo(pts[p0] ?? 0, pts[p0 + 1] ?? 12);
        ctx.lineTo(pts[p1] ?? 0, pts[p1 + 1] ?? 12);
        ctx.stroke();
      }

      if (!reduced) {
        raf = requestAnimationFrame(drawFrame);
      }
    }

    ctx.restore();
  };

  return {
    startSearching() {
      searching = true;
      searchStart = performance.now();
      if (!raf) raf = requestAnimationFrame(drawFrame);
    },
    stopSearching() {
      searching = false;
      if (burstStart === 0 && ctx) {
        const { w, h, dpr } = resize();
        ctx.save();
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, w, h);
        ctx.restore();
      }
    },
    triggerRefreshBurst() {
      burstStart = performance.now();
      if (!raf) raf = requestAnimationFrame(drawFrame);
    },
    destroy() {
      cancelAnimationFrame(raf);
    },
  };
}

/**
 * Attaches Vein's hover-only blood droplet FX beneath a CTA button.
 * Calm at rest; on hover shows a single strictly downward varying-X glossy drop.
 */
export function attachButtonBloodDrip(
  button: HTMLElement,
  wasm: VeinWasmEngine,
  primary: boolean,
): () => void {
  const dropCanvas = document.createElement("canvas");
  dropCanvas.className = "btn-drip-canvas";
  dropCanvas.setAttribute("aria-hidden", "true");
  button.appendChild(dropCanvas);

  const ctx = dropCanvas.getContext("2d");
  let hovered = false;
  let hoverStart = 0;
  let raf = 0;

  const render = (now: number) => {
    raf = 0;
    if (!ctx) return;
    const w = Math.max(40, Math.round(button.getBoundingClientRect().width || 120));
    const h = 24;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    if (dropCanvas.width !== w * dpr || dropCanvas.height !== h * dpr) {
      dropCanvas.width = w * dpr;
      dropCanvas.height = h * dpr;
      dropCanvas.style.width = `${w}px`;
      dropCanvas.style.height = `${h}px`;
    }
    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    if (hovered) {
      const reduced = prefersReducedMotion();
      const out = wasm.buttonDrip(now - hoverStart, w, primary, reduced);
      if ((out[0] ?? 0) > 0.5) {
        const dr = out[3] ?? 2;
        const dt = out[4] ?? 2;
        drawFallingTeardrop(
          ctx,
          out[1] ?? w * 0.5,
          2 + (out[2] ?? 0),
          dr,
          Math.max(0.8, dt / Math.max(1.2, dr)),
          out[5] ?? 0.9,
        );
      }
      if (!reduced) {
        raf = requestAnimationFrame(render);
      }
    }
    ctx.restore();
  };

  const onEnter = () => {
    hovered = true;
    hoverStart = performance.now();
    if (!raf) raf = requestAnimationFrame(render);
  };
  const onLeave = () => {
    hovered = false;
    cancelAnimationFrame(raf);
    raf = 0;
    if (ctx) {
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, dropCanvas.width, dropCanvas.height);
      ctx.restore();
    }
  };

  button.addEventListener("pointerenter", onEnter);
  button.addEventListener("pointerleave", onLeave);

  return () => {
    cancelAnimationFrame(raf);
    button.removeEventListener("pointerenter", onEnter);
    button.removeEventListener("pointerleave", onLeave);
    dropCanvas.remove();
  };
}
