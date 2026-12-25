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

function drawBloodDrop(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  radius: number,
  tailLen: number,
  alpha: number,
): void {
  if (alpha <= 0.01 || radius <= 0.3) return;
  const hasTail = tailLen > 1.0;
  const topY = y - tailLen;
  const midY = y - tailLen * 0.42;

  ctx.lineCap = "round";

  // Pass 1: dark coagulated outer occlusion
  ctx.strokeStyle = `rgba(32, 1, 4, ${(alpha * 0.9).toFixed(3)})`;
  if (hasTail) {
    ctx.lineWidth = radius * 0.34;
    ctx.beginPath();
    ctx.moveTo(x, topY);
    ctx.lineTo(x, midY);
    ctx.stroke();

    ctx.lineWidth = radius * 1.15;
    ctx.beginPath();
    ctx.moveTo(x, midY);
    ctx.lineTo(x, y);
    ctx.stroke();
  }
  ctx.lineWidth = radius * 2.18;
  ctx.beginPath();
  ctx.moveTo(x, y);
  ctx.lineTo(x, y + 0.1);
  ctx.stroke();

  // Pass 2: deep venous crimson body
  ctx.strokeStyle = `rgba(108, 3, 10, ${(alpha * 0.98).toFixed(3)})`;
  if (hasTail) {
    ctx.lineWidth = radius * 0.22;
    ctx.beginPath();
    ctx.moveTo(x, topY + 0.5);
    ctx.lineTo(x, midY);
    ctx.stroke();

    ctx.lineWidth = radius * 0.88;
    ctx.beginPath();
    ctx.moveTo(x, midY);
    ctx.lineTo(x, y);
    ctx.stroke();
  }
  ctx.lineWidth = radius * 1.88;
  ctx.beginPath();
  ctx.moveTo(x, y);
  ctx.lineTo(x, y + 0.1);
  ctx.stroke();

  // Pass 3: arterial crimson core
  ctx.strokeStyle = `rgba(204, 16, 30, ${(alpha * 0.96).toFixed(3)})`;
  if (hasTail) {
    ctx.lineWidth = radius * 0.46;
    ctx.beginPath();
    ctx.moveTo(x - radius * 0.1, midY + 1.0);
    ctx.lineTo(x - radius * 0.14, y);
    ctx.stroke();
  }
  ctx.lineWidth = radius * 1.24;
  ctx.beginPath();
  ctx.moveTo(x - radius * 0.18, y - radius * 0.1);
  ctx.lineTo(x - radius * 0.18, y - radius * 0.02);
  ctx.stroke();

  // Pass 4: wet glossy specular glint
  ctx.strokeStyle = `rgba(255, 160, 168, ${(alpha * 0.94).toFixed(3)})`;
  ctx.lineWidth = radius * 0.42;
  ctx.beginPath();
  ctx.moveTo(x - radius * 0.34, y - radius * 0.3);
  ctx.lineTo(x - radius * 0.34, y - radius * 0.24);
  ctx.stroke();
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
  logoImg.onload = () => {
    glowMask = buildRedFissureGlowMask(logoImg);
    logoReady = true;
  };
  logoImg.src = "/vein-logo.png";

  let visible = true;
  let raf = 0;
  const start = performance.now();

  const render = (now: number) => {
    raf = 0;
    if (!visible || document.hidden) return;
    const reduced = prefersReducedMotion();
    const elapsedMs = now - start;
    const beat = reduced ? 0.42 : wasm.cardiacPulse(elapsedMs);
    const cx = SPLASH_W * 0.5;

    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, SPLASH_W, SPLASH_H);

    // 1. Volcanic crimson breathing aura behind the obsidian stone
    const breathe = 1 + beat * 0.09;
    const grad = ctx.createRadialGradient(cx, LOGO_CY, 12, cx, LOGO_CY, 118 * breathe);
    grad.addColorStop(0, `rgba(200, 16, 30, ${(0.48 + beat * 0.28).toFixed(3)})`);
    grad.addColorStop(0.55, `rgba(100, 4, 12, ${(0.36 + beat * 0.14).toFixed(3)})`);
    grad.addColorStop(1, "rgba(22, 1, 3, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.arc(cx, LOGO_CY, 124 * breathe, 0, Math.PI * 2);
    ctx.fill();

    // 2. Soft wet crimson meniscus lip hugging the bottom stone edge
    const lipY = 162;
    ctx.lineCap = "round";
    ctx.strokeStyle = "rgba(32, 1, 4, 0.84)";
    ctx.lineWidth = 4.6;
    ctx.beginPath();
    ctx.moveTo(cx - 38, lipY);
    ctx.lineTo(cx + 38, lipY);
    ctx.stroke();

    ctx.strokeStyle = "rgba(108, 3, 10, 0.92)";
    ctx.lineWidth = 2.8;
    ctx.beginPath();
    ctx.moveTo(cx - 36, lipY);
    ctx.lineTo(cx + 36, lipY);
    ctx.stroke();

    ctx.strokeStyle = "rgba(220, 24, 38, 0.56)";
    ctx.lineWidth = 0.9;
    ctx.beginPath();
    ctx.moveTo(cx - 28, lipY - 0.5);
    ctx.lineTo(cx + 26, lipY - 0.5);
    ctx.stroke();

    // 3. Five staggered glossy viscous blood streams driven by Blood-WASM
    const drips = wasm.dripsStep(elapsedMs, cx, reduced);
    for (let s = 0; s < 5; s++) {
      const base = s * 43;
      // Separate passes eliminate horizontal CAP_ROUND seam stripes
      const drawPass = (color: string, addW: number, scaleW: number, offX: number) => {
        ctx.strokeStyle = color;
        for (let i = 1; i <= 10; i++) {
          const p0 = base + (i - 1) * 3;
          const p1 = base + i * 3;
          ctx.lineWidth = (drips[p1 + 2] ?? 1) * scaleW + addW;
          ctx.beginPath();
          ctx.moveTo((drips[p0] ?? 0) + offX, drips[p0 + 1] ?? 0);
          ctx.lineTo((drips[p1] ?? 0) + offX, drips[p1 + 1] ?? 0);
          ctx.stroke();
        }
      };
      drawPass("rgba(32, 1, 4, 0.90)", 1.5, 1, 0);
      drawPass("rgba(108, 3, 10, 0.98)", 0, 1, 0);
      drawPass("rgba(204, 16, 30, 0.92)", 0, 0.46, -0.55);

      const tipBase = base + 33;
      drawBloodDrop(
        ctx,
        drips[tipBase] ?? cx,
        drips[tipBase + 1] ?? lipY,
        drips[tipBase + 2] ?? 3,
        drips[tipBase + 3] ?? 4,
        1,
      );

      const dropBase = base + 37;
      if ((drips[dropBase] ?? 0) > 0.5) {
        drawBloodDrop(
          ctx,
          drips[dropBase + 1] ?? cx,
          drips[dropBase + 2] ?? lipY,
          drips[dropBase + 3] ?? 3,
          drips[dropBase + 4] ?? 6,
          drips[dropBase + 5] ?? 0,
        );
      }
    }

    // 4. Centered obsidian emblem with subtle red V-fissure heartbeat pulse (NO diagonal shine)
    const entryT = reduced ? 1 : Math.min(1, elapsedMs / 480);
    const easedEntry = 1 - Math.pow(1 - entryT, 3);
    const logoScale = (0.88 + 0.12 * easedEntry) * (1 + (reduced ? 0 : beat * 0.008));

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
        const vPulseAlpha = reduced ? 0.14 : 0.04 + beat * 0.42;
        ctx.save();
        ctx.globalCompositeOperation = "screen";
        ctx.globalAlpha = vPulseAlpha;
        ctx.drawImage(glowMask, LOGO_X, LOGO_Y, LOGO_SIZE, LOGO_SIZE);
        ctx.restore();
      }
    }
    ctx.restore();

    // Subtle crimson rim pulsing with heartbeat
    drawRoundedSquircle(ctx, LOGO_X, LOGO_Y, LOGO_SIZE, 22);
    const rimR = Math.round(110 + (224 - 110) * beat);
    const rimG = Math.round(16 + (38 - 16) * beat);
    const rimB = Math.round(24 + (50 - 24) * beat);
    ctx.strokeStyle = `rgba(${rimR}, ${rimG}, ${rimB}, ${(0.72 + beat * 0.18).toFixed(3)})`;
    ctx.lineWidth = 1.25;
    ctx.stroke();
    ctx.restore();

    // 5. Floating tracked V E I N wordmark
    ctx.font = '600 11.5px "Space Grotesk", "Inter", sans-serif';
    ctx.fillStyle = "rgba(242, 214, 218, 0.88)";
    ctx.textAlign = "center";
    ctx.textBaseline = "top";
    ctx.fillText("V  E  I  N", cx, 24);

    // 6. Seven drifting ember sparks driven by Blood-WASM
    const embers = wasm.embersStep(elapsedMs, beat, reduced);
    for (let i = 0; i < 7; i++) {
      const ex = embers[i * 3] ?? 0;
      const ey = embers[i * 3 + 1] ?? 0;
      const ea = embers[i * 3 + 2] ?? 0;
      if (ea > 0.04) {
        ctx.strokeStyle = `rgba(255, 42, 54, ${(ea * 0.65).toFixed(3)})`;
        ctx.lineWidth = 4.4;
        ctx.beginPath();
        ctx.moveTo(ex, ey);
        ctx.lineTo(ex, ey + 0.1);
        ctx.stroke();

        ctx.strokeStyle = `rgba(255, 194, 180, ${(ea * 0.95).toFixed(3)})`;
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.moveTo(ex, ey);
        ctx.lineTo(ex, ey + 0.1);
        ctx.stroke();
      }
    }

    ctx.restore();
    if (!reduced) {
      raf = requestAnimationFrame(render);
    }
  };

  const schedule = () => {
    if (!raf && visible && !document.hidden) {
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

  const resize = () => {
    const rect = canvas.getBoundingClientRect();
    const w = Math.max(200, Math.floor(rect.width || 600));
    const h = 24;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = w * dpr;
    canvas.height = h * dpr;
    canvas.style.height = `${h}px`;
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
        drawBloodDrop(
          ctx,
          out[1] ?? w * 0.5,
          2 + (out[2] ?? 0),
          out[3] ?? 2,
          out[4] ?? 2,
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
