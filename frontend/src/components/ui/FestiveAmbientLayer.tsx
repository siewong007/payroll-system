import { useEffect, useRef, useState } from 'react';
import { useInRouterContext, useLocation } from 'react-router';
import { useAppearance } from '@/context/ThemeContext';
import { FESTIVE_THEME_SPECS, type ActiveFestiveTheme } from '@/lib/festiveThemes';

interface Snowball {
  x: number;
  y: number;
  r: number;
  speed: number;
  swayAmp: number;
  swayFreq: number;
  phase: number;
  alpha: number;
  layer: 0 | 1 | 2;
}

interface Spark {
  x: number;
  y: number;
  r: number;
  speed: number;
  drift: number;
  phase: number;
  twinkle: number;
  isStar: boolean;
  gold: boolean;
}

interface HairlineRing {
  xFrac: number;
  yFrac: number;
  age: number;
  duration: number;
  maxRadius: number;
}

interface RayaStar {
  x: number;
  y: number;
  size: number;
  speedY: number;
  speedX: number;
  angle: number;
  spin: number;
  alpha: number;
  phase: number;
  kind: 'star' | 'diamond' | 'mote';
}

interface DiyaOrb {
  x: number;
  y: number;
  r: number;
  speed: number;
  sway: number;
  phase: number;
  alpha: number;
}

interface KolamLotus {
  xFrac: number;
  yFrac: number;
  radius: number;
  angle: number;
  spin: number;
  alpha: number;
}

type SceneState =
  | { kind: 'christmas'; flakes: Snowball[] }
  | { kind: 'new_year'; sparks: Spark[]; rings: HairlineRing[] }
  | { kind: 'hari_raya'; items: RayaStar[] }
  | { kind: 'deepavali'; orbs: DiyaOrb[]; lotuses: KolamLotus[] };

function createSeededRandom(seedInit: number): () => number {
  let s = seedInit >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 4294967296;
  };
}

function buildScene(
  theme: ActiveFestiveTheme,
  width: number,
  height: number,
): SceneState {
  const rand = createSeededRandom(
    theme.length * 9973 + Math.round(width) * 31 + Math.round(height) * 17,
  );
  const spec = FESTIVE_THEME_SPECS[theme].nativePalette;
  const areaMp = Math.max(0.35, (width * height) / 1_000_000);
  const count = Math.min(
    spec.maxParticles,
    Math.max(16, Math.round(areaMp * spec.densityPerMegapixel)),
  );
  const [minSpeed, maxSpeed] = spec.speedRangePxPerSec;

  if (theme === 'christmas') {
    const flakes: Snowball[] = Array.from({ length: count }, (_, idx) => {
      const layer = (idx % 3) as 0 | 1 | 2;
      const r =
        layer === 0
          ? 1.6 + rand() * 1.0
          : layer === 1
            ? 3.0 + rand() * 1.8
            : 5.0 + rand() * 2.6;
      const speedFactor = layer === 0 ? 0.55 : layer === 1 ? 0.85 : 1.15;
      return {
        x: rand() * width,
        y: rand() * height,
        r,
        speed: (minSpeed + rand() * (maxSpeed - minSpeed)) * speedFactor,
        swayAmp: 6 + layer * 5 + rand() * 6,
        swayFreq: 0.4 + rand() * 0.5,
        phase: rand() * Math.PI * 2,
        alpha: layer === 0 ? 0.34 + rand() * 0.16 : layer === 1 ? 0.46 + rand() * 0.18 : 0.56 + rand() * 0.16,
        layer,
      };
    });
    return { kind: 'christmas', flakes };
  }

  if (theme === 'new_year') {
    const sparks: Spark[] = Array.from({ length: count }, (_, idx) => ({
      x: rand() * width,
      y: rand() * height,
      r: 1.4 + rand() * 2.2,
      speed: minSpeed + rand() * (maxSpeed - minSpeed),
      drift: (rand() - 0.5) * 8,
      phase: rand() * Math.PI * 2,
      twinkle: 1.2 + rand() * 1.8,
      isStar: idx % 3 === 0,
      gold: idx % 4 !== 0,
    }));
    const rings: HairlineRing[] = [
      { xFrac: 0.14, yFrac: 0.22, age: 0.6, duration: 4.8, maxRadius: 72 },
      { xFrac: 0.86, yFrac: 0.28, age: 2.3, duration: 5.2, maxRadius: 84 },
      { xFrac: 0.82, yFrac: 0.78, age: 3.9, duration: 5.0, maxRadius: 68 },
    ];
    return { kind: 'new_year', sparks, rings };
  }

  if (theme === 'hari_raya') {
    const items: RayaStar[] = Array.from({ length: count }, (_, idx) => {
      const kind: RayaStar['kind'] =
        idx % 4 === 0 ? 'star' : idx % 4 === 1 ? 'diamond' : 'mote';
      return {
        x: rand() * width,
        y: rand() * height,
        size: kind === 'star' ? 9 + rand() * 8 : kind === 'diamond' ? 7 + rand() * 6 : 1.6 + rand() * 1.8,
        speedY: minSpeed + rand() * (maxSpeed - minSpeed),
        speedX: (rand() - 0.5) * 6,
        angle: rand() * Math.PI,
        spin: (rand() > 0.5 ? 1 : -1) * (0.04 + rand() * 0.08),
        alpha: kind === 'mote' ? 0.34 + rand() * 0.28 : 0.18 + rand() * 0.14,
        phase: rand() * Math.PI * 2,
        kind,
      };
    });
    return { kind: 'hari_raya', items };
  }

  const orbs: DiyaOrb[] = Array.from({ length: count }, () => ({
    x: rand() * width,
    y: rand() * height,
    r: 2.2 + rand() * 3.6,
    speed: minSpeed + rand() * (maxSpeed - minSpeed),
    sway: 5 + rand() * 9,
    phase: rand() * Math.PI * 2,
    alpha: 0.28 + rand() * 0.3,
  }));
  const lotuses: KolamLotus[] = [
    { xFrac: 0.11, yFrac: 0.24, radius: Math.min(width, height) * 0.09, angle: 0.2, spin: 0.025, alpha: 0.11 },
    { xFrac: 0.89, yFrac: 0.76, radius: Math.min(width, height) * 0.11, angle: 1.1, spin: -0.02, alpha: 0.1 },
  ];
  return { kind: 'deepavali', orbs, lotuses };
}

function drawFourPointStar(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  radius: number,
  color: string,
  alpha: number,
) {
  ctx.save();
  ctx.globalAlpha = alpha;
  ctx.strokeStyle = color;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(x - radius, y);
  ctx.lineTo(x + radius, y);
  ctx.moveTo(x, y - radius);
  ctx.lineTo(x, y + radius);
  const diag = radius * 0.45;
  ctx.moveTo(x - diag, y - diag);
  ctx.lineTo(x + diag, y + diag);
  ctx.moveTo(x + diag, y - diag);
  ctx.lineTo(x - diag, y + diag);
  ctx.stroke();
  ctx.restore();
}

function drawRubElHizb(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  angle: number,
  color: string,
  alpha: number,
) {
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(angle);
  ctx.globalAlpha = alpha;
  ctx.strokeStyle = color;
  ctx.lineWidth = 1;
  const half = size / 2;
  ctx.strokeRect(-half, -half, size, size);
  ctx.rotate(Math.PI / 4);
  ctx.strokeRect(-half, -half, size, size);
  ctx.restore();
}

function drawKolamLotus(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  radius: number,
  angle: number,
  color: string,
  alpha: number,
) {
  const petals = 8;
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(angle);
  ctx.globalAlpha = alpha;
  ctx.strokeStyle = color;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.arc(0, 0, radius * 0.22, 0, Math.PI * 2);
  ctx.stroke();
  for (let i = 0; i < petals; i++) {
    ctx.rotate((Math.PI * 2) / petals);
    ctx.beginPath();
    ctx.moveTo(0, -radius * 0.24);
    ctx.quadraticCurveTo(radius * 0.22, -radius * 0.62, 0, -radius);
    ctx.quadraticCurveTo(-radius * 0.22, -radius * 0.62, 0, -radius * 0.24);
    ctx.stroke();
  }
  ctx.restore();
}

interface SpriteEntry {
  canvas: HTMLCanvasElement;
  logicalSize: number;
}

interface SpriteBank {
  christmas?: [SpriteEntry, SpriteEntry, SpriteEntry];
  newYear?: {
    goldOrb: SpriteEntry;
    indigoOrb: SpriteEntry;
    goldStar: SpriteEntry;
    indigoStar: SpriteEntry;
  };
  hariRaya?: {
    emeraldStar: SpriteEntry;
    goldDiamond: SpriteEntry;
    goldMote: SpriteEntry;
  };
  deepavali?: {
    orb: SpriteEntry;
    lotus: SpriteEntry;
  };
}

function releaseSpriteBank(sprites: SpriteBank | null): void {
  if (!sprites) return;
  const zeroEntry = (entry: SpriteEntry) => {
    entry.canvas.width = 0;
    entry.canvas.height = 0;
  };
  sprites.christmas?.forEach(zeroEntry);
  if (sprites.newYear) {
    zeroEntry(sprites.newYear.goldOrb);
    zeroEntry(sprites.newYear.indigoOrb);
    zeroEntry(sprites.newYear.goldStar);
    zeroEntry(sprites.newYear.indigoStar);
  }
  if (sprites.hariRaya) {
    zeroEntry(sprites.hariRaya.emeraldStar);
    zeroEntry(sprites.hariRaya.goldDiamond);
    zeroEntry(sprites.hariRaya.goldMote);
  }
  if (sprites.deepavali) {
    zeroEntry(sprites.deepavali.orb);
    zeroEntry(sprites.deepavali.lotus);
  }
}

function makeOffscreenSprite(
  logicalSize: number,
  dpr: number,
  paint: (ctx: CanvasRenderingContext2D, center: number) => void,
): SpriteEntry | null {
  if (typeof document === 'undefined') return null;
  const offscreen = document.createElement('canvas');
  offscreen.width = Math.max(1, Math.ceil(logicalSize * dpr));
  offscreen.height = Math.max(1, Math.ceil(logicalSize * dpr));
  let octx: CanvasRenderingContext2D | null;
  try {
    octx = offscreen.getContext('2d');
  } catch {
    return null;
  }
  if (!octx) return null;
  octx.setTransform?.(dpr, 0, 0, dpr, 0, 0);
  paint(octx, logicalSize / 2);
  return { canvas: offscreen, logicalSize };
}

function buildSpriteBank(
  theme: ActiveFestiveTheme,
  isDark: boolean,
  dpr: number,
  canBlit: boolean,
): SpriteBank | null {
  if (!canBlit) return null;

  if (theme === 'christmas') {
    const radii = [2.6, 4.8, 7.6] as const;
    const entries = radii.map((r) =>
      makeOffscreenSprite(r * 2 + 4, dpr, (octx, c) => {
        const grad = octx.createRadialGradient(
          c - r * 0.32,
          c - r * 0.32,
          r * 0.1,
          c,
          c,
          r,
        );
        if (isDark) {
          grad.addColorStop(0, '#ffffff');
          grad.addColorStop(0.55, '#dbeafe');
          grad.addColorStop(1, 'rgba(147, 197, 253, 0)');
        } else {
          grad.addColorStop(0, '#ffffff');
          grad.addColorStop(0.62, '#bfd3e6');
          grad.addColorStop(1, 'rgba(100, 130, 165, 0.08)');
        }
        octx.fillStyle = grad;
        octx.beginPath();
        octx.arc(c, c, r, 0, Math.PI * 2);
        octx.fill();
      }),
    );
    if (entries[0] && entries[1] && entries[2]) {
      return { christmas: [entries[0], entries[1], entries[2]] };
    }
    return null;
  }

  if (theme === 'new_year') {
    const goldColor = isDark ? '#e6c675' : '#9a7322';
    const indigoColor = isDark ? '#a5b4fc' : '#4338ca';
    const paintOrb = (color: string) =>
      makeOffscreenSprite(12, dpr, (octx, c) => {
        octx.fillStyle = color;
        octx.beginPath();
        octx.arc(c, c, 4, 0, Math.PI * 2);
        octx.fill();
      });
    const paintStar = (color: string) =>
      makeOffscreenSprite(24, dpr, (octx, c) => {
        drawFourPointStar(octx, c, c, 9.5, color, 1);
      });
    const goldOrb = paintOrb(goldColor);
    const indigoOrb = paintOrb(indigoColor);
    const goldStar = paintStar(goldColor);
    const indigoStar = paintStar(indigoColor);
    if (goldOrb && indigoOrb && goldStar && indigoStar) {
      return { newYear: { goldOrb, indigoOrb, goldStar, indigoStar } };
    }
    return null;
  }

  if (theme === 'hari_raya') {
    const emerald = isDark ? '#34d399' : '#047857';
    const gold = isDark ? '#e6c675' : '#b48224';
    const emeraldStar = makeOffscreenSprite(32, dpr, (octx, c) => {
      drawRubElHizb(octx, c, c, 17, 0, emerald, 1);
    });
    const goldDiamond = makeOffscreenSprite(24, dpr, (octx, c) => {
      octx.save();
      octx.translate(c, c);
      octx.rotate(Math.PI / 4);
      octx.strokeStyle = gold;
      octx.lineWidth = 1;
      octx.strokeRect(-7, -7, 14, 14);
      octx.restore();
    });
    const goldMote = makeOffscreenSprite(12, dpr, (octx, c) => {
      octx.fillStyle = gold;
      octx.beginPath();
      octx.arc(c, c, 4, 0, Math.PI * 2);
      octx.fill();
    });
    if (emeraldStar && goldDiamond && goldMote) {
      return { hariRaya: { emeraldStar, goldDiamond, goldMote } };
    }
    return null;
  }

  const lotusColor = isDark ? '#fbbf24' : '#b45309';
  const orb = makeOffscreenSprite(36, dpr, (octx, c) => {
    const r = 15;
    const grad = octx.createRadialGradient(c, c, r * 0.06, c, c, r);
    if (isDark) {
      grad.addColorStop(0, '#fef3c7');
      grad.addColorStop(0.45, 'rgba(251, 191, 36, 0.55)');
      grad.addColorStop(1, 'rgba(249, 115, 22, 0)');
    } else {
      grad.addColorStop(0, '#f59e0b');
      grad.addColorStop(0.5, 'rgba(217, 119, 6, 0.35)');
      grad.addColorStop(1, 'rgba(154, 52, 18, 0)');
    }
    octx.fillStyle = grad;
    octx.beginPath();
    octx.arc(c, c, r, 0, Math.PI * 2);
    octx.fill();
  });
  const lotus = makeOffscreenSprite(220, dpr, (octx, c) => {
    drawKolamLotus(octx, c, c, 100, 0, lotusColor, 1);
  });
  if (orb && lotus) {
    return { deepavali: { orb, lotus } };
  }
  return null;
}

function renderScene(
  ctx: CanvasRenderingContext2D,
  scene: SceneState,
  sprites: SpriteBank | null,
  width: number,
  height: number,
  elapsedSec: number,
  dt: number,
  isDark: boolean,
  animate: boolean,
) {
  ctx.clearRect(0, 0, width, height);

  if (scene.kind === 'christmas') {
    const atlas = sprites?.christmas;
    for (const f of scene.flakes) {
      if (animate) {
        f.y += f.speed * dt;
        if (f.y - f.r > height) {
          f.y = -f.r * 2;
          f.x = ((f.x + width * 0.13) % width + width) % width;
        }
      }
      const x = f.x + Math.sin(elapsedSec * f.swayFreq + f.phase) * f.swayAmp;
      const y = f.y;
      if (atlas) {
        const sprite = atlas[f.layer];
        const size = f.r * 2.1;
        ctx.globalAlpha = f.alpha;
        ctx.drawImage(sprite.canvas, x - size / 2, y - size / 2, size, size);
      } else {
        ctx.save();
        ctx.globalAlpha = f.alpha;
        const grad = ctx.createRadialGradient(
          x - f.r * 0.32,
          y - f.r * 0.32,
          f.r * 0.1,
          x,
          y,
          f.r,
        );
        if (isDark) {
          grad.addColorStop(0, '#ffffff');
          grad.addColorStop(0.55, '#dbeafe');
          grad.addColorStop(1, 'rgba(147, 197, 253, 0)');
        } else {
          grad.addColorStop(0, '#ffffff');
          grad.addColorStop(0.62, '#bfd3e6');
          grad.addColorStop(1, 'rgba(100, 130, 165, 0.08)');
        }
        ctx.fillStyle = grad;
        ctx.beginPath();
        ctx.arc(x, y, f.r, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
      }
    }
    ctx.globalAlpha = 1;
    return;
  }

  if (scene.kind === 'new_year') {
    const goldColor = isDark ? '#e6c675' : '#9a7322';
    const indigoColor = isDark ? '#a5b4fc' : '#4338ca';
    const atlas = sprites?.newYear;

    for (const ring of scene.rings) {
      if (animate) {
        ring.age = (ring.age + dt) % ring.duration;
      }
      const progress = ring.age / ring.duration;
      const radius = 8 + progress * ring.maxRadius;
      const alpha = (1 - progress) * (isDark ? 0.2 : 0.14);
      ctx.save();
      ctx.globalAlpha = alpha;
      ctx.strokeStyle = goldColor;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.arc(width * ring.xFrac, height * ring.yFrac, radius, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }

    for (const s of scene.sparks) {
      if (animate) {
        s.y -= s.speed * dt;
        s.x += s.drift * dt;
        if (s.y + s.r * 2 < 0) {
          s.y = height + s.r * 2;
        }
        if (s.x < -10) s.x = width + 10;
        if (s.x > width + 10) s.x = -10;
      }
      const pulse = 0.55 + 0.45 * Math.sin(elapsedSec * s.twinkle + s.phase);
      const alpha = (isDark ? 0.55 : 0.42) * pulse;
      if (atlas) {
        const sprite = s.isStar
          ? s.gold
            ? atlas.goldStar
            : atlas.indigoStar
          : s.gold
            ? atlas.goldOrb
            : atlas.indigoOrb;
        const size = s.isStar ? s.r * 5.6 : s.r * 3;
        ctx.globalAlpha = alpha;
        ctx.drawImage(sprite.canvas, s.x - size / 2, s.y - size / 2, size, size);
      } else {
        const color = s.gold ? goldColor : indigoColor;
        if (s.isStar) {
          drawFourPointStar(ctx, s.x, s.y, s.r * 2.3, color, alpha);
        } else {
          ctx.save();
          ctx.globalAlpha = alpha;
          ctx.fillStyle = color;
          ctx.beginPath();
          ctx.arc(s.x, s.y, s.r, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        }
      }
    }
    ctx.globalAlpha = 1;
    return;
  }

  if (scene.kind === 'hari_raya') {
    const emerald = isDark ? '#34d399' : '#047857';
    const gold = isDark ? '#e6c675' : '#b48224';
    const atlas = sprites?.hariRaya;

    for (const item of scene.items) {
      if (animate) {
        item.y -= item.speedY * dt;
        item.x += item.speedX * dt;
        item.angle += item.spin * dt;
        if (item.y < -20) item.y = height + 20;
        if (item.x < -20) item.x = width + 20;
        if (item.x > width + 20) item.x = -20;
      }
      const breathe = 0.72 + 0.28 * Math.sin(elapsedSec * 1.1 + item.phase);
      if (atlas) {
        const alpha = item.alpha * breathe;
        if (item.kind === 'mote') {
          const size = item.size * 3;
          ctx.globalAlpha = alpha;
          ctx.drawImage(atlas.goldMote.canvas, item.x - size / 2, item.y - size / 2, size, size);
        } else {
          const sprite = item.kind === 'star' ? atlas.emeraldStar : atlas.goldDiamond;
          const size = item.size * 1.85;
          ctx.save();
          ctx.globalAlpha = alpha;
          ctx.translate(item.x, item.y);
          ctx.rotate(item.angle);
          ctx.drawImage(sprite.canvas, -size / 2, -size / 2, size, size);
          ctx.restore();
        }
      } else if (item.kind === 'star') {
        drawRubElHizb(ctx, item.x, item.y, item.size, item.angle, emerald, item.alpha * breathe);
      } else if (item.kind === 'diamond') {
        ctx.save();
        ctx.translate(item.x, item.y);
        ctx.rotate(item.angle + Math.PI / 4);
        ctx.globalAlpha = item.alpha * breathe;
        ctx.strokeStyle = gold;
        ctx.lineWidth = 1;
        ctx.strokeRect(-item.size / 2, -item.size / 2, item.size, item.size);
        ctx.restore();
      } else {
        ctx.save();
        ctx.globalAlpha = item.alpha * breathe;
        ctx.fillStyle = gold;
        ctx.beginPath();
        ctx.arc(item.x, item.y, item.size, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
      }
    }
    ctx.globalAlpha = 1;
    return;
  }

  const lotusColor = isDark ? '#fbbf24' : '#b45309';
  const atlas = sprites?.deepavali;
  for (const lotus of scene.lotuses) {
    if (animate) {
      lotus.angle += lotus.spin * dt;
    }
    const lotusAlpha = isDark ? lotus.alpha : lotus.alpha * 0.9;
    if (atlas) {
      const size = lotus.radius * 2.2;
      ctx.save();
      ctx.globalAlpha = lotusAlpha;
      ctx.translate(width * lotus.xFrac, height * lotus.yFrac);
      ctx.rotate(lotus.angle);
      ctx.drawImage(atlas.lotus.canvas, -size / 2, -size / 2, size, size);
      ctx.restore();
    } else {
      drawKolamLotus(
        ctx,
        width * lotus.xFrac,
        height * lotus.yFrac,
        lotus.radius,
        lotus.angle,
        lotusColor,
        lotusAlpha,
      );
    }
  }

  for (const orb of scene.orbs) {
    if (animate) {
      orb.y -= orb.speed * dt;
      if (orb.y + orb.r * 3 < 0) {
        orb.y = height + orb.r * 3;
      }
    }
    const x = orb.x + Math.sin(elapsedSec * 0.8 + orb.phase) * orb.sway;
    const flicker = 0.75 + 0.25 * Math.sin(elapsedSec * 2.1 + orb.phase);
    const outerR = orb.r * 2.6;
    if (atlas) {
      const size = outerR * 2.4;
      ctx.globalAlpha = orb.alpha * flicker;
      ctx.drawImage(atlas.orb.canvas, x - size / 2, orb.y - size / 2, size, size);
    } else {
      ctx.save();
      ctx.globalAlpha = orb.alpha * flicker;
      const grad = ctx.createRadialGradient(x, orb.y, orb.r * 0.15, x, orb.y, outerR);
      if (isDark) {
        grad.addColorStop(0, '#fef3c7');
        grad.addColorStop(0.45, 'rgba(251, 191, 36, 0.55)');
        grad.addColorStop(1, 'rgba(249, 115, 22, 0)');
      } else {
        grad.addColorStop(0, '#f59e0b');
        grad.addColorStop(0.5, 'rgba(217, 119, 6, 0.35)');
        grad.addColorStop(1, 'rgba(154, 52, 18, 0)');
      }
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.arc(x, orb.y, outerR, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }
  }
  ctx.globalAlpha = 1;
}

function FestiveAmbientLayerInner({ pathname }: { pathname: string }) {
  const { resolvedFestive, resolvedTheme, festiveMotion } = useAppearance();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [prefersReducedMotion, setPrefersReducedMotion] = useState<boolean>(() => {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  });

  useEffect(() => {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return;
    const media = window.matchMedia('(prefers-reduced-motion: reduce)');
    const onChange = (e: MediaQueryListEvent) => setPrefersReducedMotion(e.matches);
    media.addEventListener?.('change', onChange);
    return () => media.removeEventListener?.('change', onChange);
  }, []);

  const isKiosk = pathname.startsWith('/kiosk');
  const effectiveDark = isKiosk || resolvedTheme === 'dark';

  useEffect(() => {
    if (resolvedFestive === 'none' || !festiveMotion) return;
    const canvas = canvasRef.current;
    if (!canvas || typeof window === 'undefined') return;

    const isJsdom =
      typeof navigator !== 'undefined' && /jsdom/i.test(navigator.userAgent);
    const getCtx = canvas.getContext as unknown as Record<string, unknown>;
    if (isJsdom && !('mock' in getCtx)) {
      return;
    }

    let ctx: CanvasRenderingContext2D | null = null;
    try {
      ctx =
        canvas.getContext('2d', { alpha: true, desynchronized: true }) ??
        canvas.getContext('2d');
    } catch {
      try {
        ctx = canvas.getContext('2d');
      } catch {
        ctx = null;
      }
    }
    if (!ctx) return;

    const canBlit = typeof ctx.drawImage === 'function';
    let width = Math.max(window.innerWidth || 0, 320);
    let height = Math.max(window.innerHeight || 0, 320);
    let currentDpr = Math.min(window.devicePixelRatio || 1, 2);
    let scene = buildScene(resolvedFestive, width, height);
    let sprites = buildSpriteBank(resolvedFestive, effectiveDark, currentDpr, canBlit);

    const syncSize = () => {
      const nextW = Math.max(window.innerWidth || 0, 320);
      const nextH = Math.max(window.innerHeight || 0, 320);
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.round(nextW * dpr);
      canvas.height = Math.round(nextH * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      if (dpr !== currentDpr) {
        currentDpr = dpr;
        releaseSpriteBank(sprites);
        sprites = buildSpriteBank(resolvedFestive, effectiveDark, currentDpr, canBlit);
      }
      const minorMobileBarResize =
        nextW === width && Math.abs(nextH - height) < 24;
      if ((nextW !== width || nextH !== height) && !minorMobileBarResize) {
        width = nextW;
        height = nextH;
        scene = buildScene(resolvedFestive, width, height);
      } else {
        width = nextW;
        height = nextH;
      }
    };

    syncSize();

    if (prefersReducedMotion) {
      renderScene(ctx, scene, sprites, width, height, 0, 0, effectiveDark, false);
      const onResizeStatic = () => {
        syncSize();
        renderScene(ctx, scene, sprites, width, height, 0, 0, effectiveDark, false);
      };
      window.addEventListener('resize', onResizeStatic);
      return () => {
        window.removeEventListener('resize', onResizeStatic);
        releaseSpriteBank(sprites);
        canvas.width = 0;
        canvas.height = 0;
      };
    }

    const FRAME_INTERVAL_MS = 1000 / 30;
    let rafId = 0;
    let resizeRaf = 0;
    let hasRendered = false;
    let lastTime = performance.now();
    let lastRenderTime = lastTime;
    const startTime = lastTime;

    const frame = (now: number) => {
      if (!hasRendered || now - lastRenderTime >= FRAME_INTERVAL_MS) {
        const dt = Math.min(Math.max((now - lastTime) / 1000, 0), 0.1);
        lastTime = now;
        lastRenderTime = now;
        hasRendered = true;
        renderScene(
          ctx,
          scene,
          sprites,
          width,
          height,
          (now - startTime) / 1000,
          dt,
          effectiveDark,
          true,
        );
      }
      if (document.visibilityState !== 'hidden') {
        rafId = window.requestAnimationFrame(frame);
      } else {
        rafId = 0;
      }
    };

    const onVisibility = () => {
      if (document.visibilityState === 'hidden') {
        if (rafId) {
          window.cancelAnimationFrame(rafId);
          rafId = 0;
        }
      } else if (!rafId) {
        lastTime = performance.now();
        hasRendered = false;
        rafId = window.requestAnimationFrame(frame);
      }
    };

    const onResize = () => {
      if (resizeRaf) window.cancelAnimationFrame(resizeRaf);
      resizeRaf = window.requestAnimationFrame(() => {
        syncSize();
      });
    };

    window.addEventListener('resize', onResize);
    document.addEventListener('visibilitychange', onVisibility);
    if (document.visibilityState !== 'hidden') {
      rafId = window.requestAnimationFrame(frame);
    }

    return () => {
      if (rafId) window.cancelAnimationFrame(rafId);
      if (resizeRaf) window.cancelAnimationFrame(resizeRaf);
      window.removeEventListener('resize', onResize);
      document.removeEventListener('visibilitychange', onVisibility);
      releaseSpriteBank(sprites);
      canvas.width = 0;
      canvas.height = 0;
    };
  }, [effectiveDark, festiveMotion, prefersReducedMotion, resolvedFestive]);

  if (resolvedFestive === 'none') {
    return null;
  }

  return (
    <>
      <div
        aria-hidden="true"
        data-festive-accent-bar="true"
        className="festive-accent-bar no-print"
      />
      {festiveMotion && (
        <div
          aria-hidden="true"
          data-festive-layer="true"
          data-festive-theme={resolvedFestive}
          className="no-print pointer-events-none fixed inset-0 z-0 select-none overflow-hidden [contain:strict] transition-opacity duration-300"
        >
          <canvas
            ref={canvasRef}
            className="block h-full w-full pointer-events-none"
          />
        </div>
      )}
    </>
  );
}

function FestiveAmbientLayerRouterAware() {
  const { pathname } = useLocation();
  return <FestiveAmbientLayerInner pathname={pathname} />;
}

export function FestiveAmbientLayer() {
  const inRouter = useInRouterContext();
  if (inRouter) {
    return <FestiveAmbientLayerRouterAware />;
  }
  const pathname = typeof window !== 'undefined' ? window.location.pathname : '';
  return <FestiveAmbientLayerInner pathname={pathname} />;
}
