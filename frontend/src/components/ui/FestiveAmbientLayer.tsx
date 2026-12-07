import { useEffect, useRef, useState } from 'react';
import { useInRouterContext, useLocation } from 'react-router';
import { useAppearance } from '@/context/ThemeContext';
import { FESTIVE_THEME_SPECS, type ActiveFestiveTheme } from '@/lib/festiveThemes';

interface SnowFlake {
  x: number;
  y: number;
  r: number;
  speed: number;
  swayAmp: number;
  swayFreq: number;
  phase: number;
  angle: number;
  spin: number;
  alpha: number;
  layer: 0 | 1 | 2;
  kind: 'crystal' | 'crystal_bold' | 'bokeh' | 'glint';
}

interface Spark {
  x: number;
  y: number;
  r: number;
  speed: number;
  drift: number;
  phase: number;
  twinkle: number;
  kind: 'star8' | 'orb' | 'glint';
  gold: boolean;
}

interface FireworkBloom {
  xFrac: number;
  yFrac: number;
  age: number;
  duration: number;
  maxRadius: number;
  rays: number;
}

interface CnyBlossom {
  x: number;
  y: number;
  size: number;
  speedY: number;
  swayAmp: number;
  swayFreq: number;
  angle: number;
  spin: number;
  alpha: number;
  phase: number;
  kind: 'blossom' | 'ember';
}

interface CnyLanternAnchor {
  xFrac: number;
  yFrac: number;
  scale: number;
  phase: number;
  alpha: number;
}

interface RayaFloat {
  x: number;
  y: number;
  size: number;
  speedY: number;
  speedX: number;
  angle: number;
  spin: number;
  alpha: number;
  phase: number;
  kind: 'pelita' | 'crescent' | 'gem';
}

interface GeometricCorner {
  xFrac: number;
  yFrac: number;
  radius: number;
  angle: number;
  spin: number;
  alpha: number;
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

type SceneState =
  | { kind: 'christmas'; flakes: SnowFlake[] }
  | { kind: 'new_year'; sparks: Spark[]; blooms: FireworkBloom[] }
  | {
      kind: 'chinese_new_year';
      items: CnyBlossom[];
      lanterns: CnyLanternAnchor[];
      medallion: GeometricCorner;
    }
  | { kind: 'hari_raya'; items: RayaFloat[]; corners: GeometricCorner[] }
  | { kind: 'deepavali'; orbs: DiyaOrb[]; lotuses: GeometricCorner[] };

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
    const flakes: SnowFlake[] = Array.from({ length: count }, (_, idx) => {
      const layer = (idx % 3) as 0 | 1 | 2;
      const kind: SnowFlake['kind'] =
        idx % 9 === 0
          ? 'glint'
          : layer === 2 && idx % 2 === 0
            ? 'crystal_bold'
            : layer >= 1 && idx % 3 === 1
              ? 'crystal'
              : 'bokeh';
      const r =
        kind === 'glint'
          ? 2.4 + rand() * 1.4
          : layer === 0
            ? 2.2 + rand() * 1.4
            : layer === 1
              ? 4.8 + rand() * 2.4
              : 7.4 + rand() * 3.8;
      const speedFactor = layer === 0 ? 0.55 : layer === 1 ? 0.85 : 1.15;
      return {
        x: rand() * width,
        y: rand() * height,
        r,
        speed: (minSpeed + rand() * (maxSpeed - minSpeed)) * speedFactor,
        swayAmp: 6 + layer * 5 + rand() * 6,
        swayFreq: 0.35 + rand() * 0.45,
        phase: rand() * Math.PI * 2,
        angle: rand() * Math.PI * 2,
        spin: (rand() > 0.5 ? 1 : -1) * (0.12 + rand() * 0.18),
        alpha:
          kind === 'glint'
            ? 0.44 + rand() * 0.24
            : layer === 0
              ? 0.36 + rand() * 0.16
              : layer === 1
                ? 0.48 + rand() * 0.18
                : 0.58 + rand() * 0.18,
        layer,
        kind,
      };
    });
    return { kind: 'christmas', flakes };
  }

  if (theme === 'new_year') {
    const sparks: Spark[] = Array.from({ length: count }, (_, idx) => ({
      x: rand() * width,
      y: rand() * height,
      r: 1.5 + rand() * 2.4,
      speed: minSpeed + rand() * (maxSpeed - minSpeed),
      drift: (rand() - 0.5) * 8,
      phase: rand() * Math.PI * 2,
      twinkle: 1.1 + rand() * 1.7,
      kind: idx % 4 === 0 ? 'star8' : idx % 5 === 1 ? 'glint' : 'orb',
      gold: idx % 4 !== 0,
    }));
    const blooms: FireworkBloom[] = [
      { xFrac: 0.11, yFrac: 0.18, age: 0.8, duration: 5.4, maxRadius: 76, rays: 12 },
      { xFrac: 0.89, yFrac: 0.22, age: 2.7, duration: 5.8, maxRadius: 88, rays: 16 },
      { xFrac: 0.85, yFrac: 0.82, age: 4.3, duration: 5.6, maxRadius: 72, rays: 12 },
    ];
    return { kind: 'new_year', sparks, blooms };
  }

  if (theme === 'chinese_new_year') {
    const items: CnyBlossom[] = Array.from({ length: count }, (_, idx) => {
      const kind: CnyBlossom['kind'] = idx % 3 === 0 ? 'blossom' : 'ember';
      return {
        x: rand() * width,
        y: rand() * height,
        size: kind === 'blossom' ? 7.5 + rand() * 6 : 2.2 + rand() * 2.6,
        speedY: (minSpeed + rand() * (maxSpeed - minSpeed)) * (kind === 'blossom' ? 0.72 : 1.05),
        swayAmp: kind === 'blossom' ? 12 + rand() * 10 : 5 + rand() * 6,
        swayFreq: 0.45 + rand() * 0.45,
        angle: rand() * Math.PI * 2,
        spin: (rand() > 0.5 ? 1 : -1) * (0.14 + rand() * 0.2),
        alpha: kind === 'blossom' ? 0.46 + rand() * 0.24 : 0.42 + rand() * 0.3,
        phase: rand() * Math.PI * 2,
        kind,
      };
    });
    const lanterns: CnyLanternAnchor[] = [
      { xFrac: 0.08, yFrac: 0.13, scale: Math.min(width, height) * 0.0011 + 0.52, phase: 0.3, alpha: 0.54 },
      { xFrac: 0.92, yFrac: 0.16, scale: Math.min(width, height) * 0.00095 + 0.46, phase: 2.1, alpha: 0.48 },
    ];
    const medallion: GeometricCorner = {
      xFrac: 0.9,
      yFrac: 0.84,
      radius: Math.min(width, height) * 0.11,
      angle: 0.15,
      spin: 0.014,
      alpha: 0.12,
    };
    return { kind: 'chinese_new_year', items, lanterns, medallion };
  }

  if (theme === 'hari_raya') {
    const items: RayaFloat[] = Array.from({ length: count }, (_, idx) => {
      const kind: RayaFloat['kind'] =
        idx % 7 === 0 ? 'crescent' : idx % 3 === 0 ? 'gem' : 'pelita';
      return {
        x: rand() * width,
        y: rand() * height,
        size:
          kind === 'crescent'
            ? 9.5 + rand() * 4.5
            : kind === 'gem'
              ? 6 + rand() * 4.5
              : 2.4 + rand() * 3.0,
        speedY: minSpeed + rand() * (maxSpeed - minSpeed),
        speedX: (rand() - 0.5) * 6,
        angle: rand() * Math.PI * 2,
        spin: (rand() > 0.5 ? 1 : -1) * (0.04 + rand() * 0.08),
        alpha: kind === 'pelita' ? 0.46 + rand() * 0.28 : 0.3 + rand() * 0.18,
        phase: rand() * Math.PI * 2,
        kind,
      };
    });
    const corners: GeometricCorner[] = [
      { xFrac: 0.09, yFrac: 0.2, radius: Math.min(width, height) * 0.115, angle: 0, spin: 0.016, alpha: 0.15 },
      { xFrac: 0.91, yFrac: 0.82, radius: Math.min(width, height) * 0.13, angle: 0.4, spin: -0.014, alpha: 0.14 },
    ];
    return { kind: 'hari_raya', items, corners };
  }

  const orbs: DiyaOrb[] = Array.from({ length: count }, () => ({
    x: rand() * width,
    y: rand() * height,
    r: 2.4 + rand() * 3.6,
    speed: minSpeed + rand() * (maxSpeed - minSpeed),
    sway: 6 + rand() * 9,
    phase: rand() * Math.PI * 2,
    alpha: 0.42 + rand() * 0.3,
  }));
  const lotuses: GeometricCorner[] = [
    { xFrac: 0.1, yFrac: 0.22, radius: Math.min(width, height) * 0.115, angle: 0.2, spin: 0.018, alpha: 0.16 },
    { xFrac: 0.9, yFrac: 0.78, radius: Math.min(width, height) * 0.135, angle: 1.1, spin: -0.015, alpha: 0.15 },
  ];
  return { kind: 'deepavali', orbs, lotuses };
}

function drawDendriticSnowflake(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  radius: number,
  color: string,
  lineWidth: number,
) {
  ctx.save();
  ctx.translate(cx, cy);
  ctx.strokeStyle = color;
  ctx.lineWidth = lineWidth;
  ctx.lineCap = 'round';

  for (let i = 0; i < 6; i++) {
    ctx.rotate(Math.PI / 3);
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(0, -radius);
    ctx.moveTo(0, -radius * 0.45);
    ctx.lineTo(-radius * 0.22, -radius * 0.64);
    ctx.moveTo(0, -radius * 0.45);
    ctx.lineTo(radius * 0.22, -radius * 0.64);
    ctx.moveTo(0, -radius * 0.74);
    ctx.lineTo(-radius * 0.15, -radius * 0.89);
    ctx.moveTo(0, -radius * 0.74);
    ctx.lineTo(radius * 0.15, -radius * 0.89);
    ctx.stroke();
  }

  ctx.beginPath();
  for (let i = 0; i <= 6; i++) {
    const a = ((i % 6) * Math.PI) / 3;
    const px = Math.cos(a) * radius * 0.22;
    const py = Math.sin(a) * radius * 0.22;
    if (i === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  }
  ctx.stroke();
  ctx.restore();
}

function drawEightPointStarburst(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  radius: number,
  coreColor: string,
  outerColor: string,
) {
  ctx.save();
  ctx.translate(cx, cy);

  const halo = ctx.createRadialGradient(0, 0, radius * 0.04, 0, 0, radius * 0.9);
  halo.addColorStop(0, coreColor);
  halo.addColorStop(0.35, outerColor);
  halo.addColorStop(1, 'rgba(255, 255, 255, 0)');
  ctx.fillStyle = halo;
  ctx.beginPath();
  ctx.arc(0, 0, radius * 0.9, 0, Math.PI * 2);
  ctx.fill();

  const drawSpokeDiamond = (len: number, width: number, rot: number, alpha: number) => {
    ctx.save();
    ctx.rotate(rot);
    ctx.globalAlpha = alpha;
    ctx.fillStyle = coreColor;
    ctx.beginPath();
    ctx.moveTo(0, -len);
    ctx.quadraticCurveTo(width * 0.4, -width * 0.4, width, 0);
    ctx.quadraticCurveTo(width * 0.4, width * 0.4, 0, len);
    ctx.quadraticCurveTo(-width * 0.4, width * 0.4, -width, 0);
    ctx.quadraticCurveTo(-width * 0.4, -width * 0.4, 0, -len);
    ctx.fill();
    ctx.restore();
  };

  drawSpokeDiamond(radius * 0.96, radius * 0.13, 0, 0.95);
  drawSpokeDiamond(radius * 0.96, radius * 0.13, Math.PI / 2, 0.95);
  drawSpokeDiamond(radius * 0.56, radius * 0.085, Math.PI / 4, 0.72);
  drawSpokeDiamond(radius * 0.56, radius * 0.085, -Math.PI / 4, 0.72);
  ctx.restore();
}

function drawSilkLantern(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  radius: number,
  isDark: boolean,
) {
  ctx.save();
  ctx.translate(cx, cy);

  const glow = ctx.createRadialGradient(0, 0, radius * 0.15, 0, 0, radius * 1.45);
  glow.addColorStop(0, isDark ? 'rgba(253, 224, 71, 0.34)' : 'rgba(251, 191, 36, 0.24)');
  glow.addColorStop(0.55, isDark ? 'rgba(220, 38, 38, 0.22)' : 'rgba(185, 28, 28, 0.12)');
  glow.addColorStop(1, 'rgba(185, 28, 28, 0)');
  ctx.fillStyle = glow;
  ctx.beginPath();
  ctx.arc(0, 0, radius * 1.45, 0, Math.PI * 2);
  ctx.fill();

  const gold = isDark ? '#fbbf24' : '#b45309';
  const crimsonDark = isDark ? '#991b1b' : '#b91c1c';
  const crimsonGlow = isDark ? '#ef4444' : '#dc2626';

  // Top hanging cord
  ctx.strokeStyle = gold;
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.moveTo(0, -radius * 1.25);
  ctx.lineTo(0, -radius * 0.8);
  ctx.stroke();

  // Ribbed ovoid lantern body
  const bodyGrad = ctx.createRadialGradient(-radius * 0.18, -radius * 0.12, radius * 0.12, 0, 0, radius * 0.92);
  bodyGrad.addColorStop(0, isDark ? '#fef08a' : '#fca5a5');
  bodyGrad.addColorStop(0.35, crimsonGlow);
  bodyGrad.addColorStop(1, crimsonDark);

  const drawOval = (rx: number, ry: number) => {
    ctx.save();
    ctx.scale?.(rx / ry, 1);
    ctx.beginPath();
    ctx.arc(0, 0, ry, 0, Math.PI * 2);
    ctx.restore();
  };

  ctx.fillStyle = bodyGrad;
  drawOval(radius * 0.88, radius * 0.72);
  ctx.fill();

  ctx.strokeStyle = gold;
  ctx.lineWidth = 1.1;
  ctx.stroke();
  for (const ribFactor of [0.35, 0.65]) {
    drawOval(radius * 0.88 * ribFactor, radius * 0.72);
    ctx.stroke();
  }

  // Top & bottom gold caps
  const drawRectFill = (rx: number, ry: number, rw: number, rh: number) => {
    ctx.beginPath();
    ctx.moveTo(rx, ry);
    ctx.lineTo(rx + rw, ry);
    ctx.lineTo(rx + rw, ry + rh);
    ctx.lineTo(rx, ry + rh);
    ctx.lineTo(rx, ry);
    ctx.fill();
  };
  ctx.fillStyle = gold;
  drawRectFill(-radius * 0.28, -radius * 0.8, radius * 0.56, radius * 0.12);
  drawRectFill(-radius * 0.28, radius * 0.68, radius * 0.56, radius * 0.12);

  // Lower silk tassels
  ctx.strokeStyle = gold;
  ctx.lineWidth = 1.2;
  for (const dx of [-radius * 0.14, 0, radius * 0.14]) {
    ctx.beginPath();
    ctx.moveTo(dx, radius * 0.8);
    ctx.lineTo(dx * 1.15, radius * 1.22);
    ctx.stroke();
  }
  ctx.restore();
}

function drawPlumBlossom(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  radius: number,
  petalColor: string,
  stamenColor: string,
) {
  ctx.save();
  ctx.translate(cx, cy);
  ctx.fillStyle = petalColor;
  for (let i = 0; i < 5; i++) {
    ctx.save();
    ctx.rotate((i * Math.PI * 2) / 5);
    ctx.beginPath();
    ctx.moveTo(0, -radius * 0.16);
    ctx.quadraticCurveTo(radius * 0.36, -radius * 0.45, radius * 0.22, -radius * 0.82);
    ctx.quadraticCurveTo(0, -radius * 0.98, -radius * 0.22, -radius * 0.82);
    ctx.quadraticCurveTo(-radius * 0.36, -radius * 0.45, 0, -radius * 0.16);
    ctx.fill();
    ctx.restore();
  }
  ctx.fillStyle = stamenColor;
  ctx.beginPath();
  ctx.arc(0, 0, radius * 0.16, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawChineseMedallion(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  radius: number,
  primary: string,
  accent: string,
) {
  ctx.save();
  ctx.translate(cx, cy);
  ctx.strokeStyle = primary;
  ctx.lineWidth = 1.15;

  // Double concentric auspicious coin / gong rings
  ctx.beginPath();
  ctx.arc(0, 0, radius, 0, Math.PI * 2);
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(0, 0, radius * 0.84, 0, Math.PI * 2);
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(0, 0, radius * 0.44, 0, Math.PI * 2);
  ctx.stroke();

  // Central square tongbao window
  const sq = radius * 0.34;
  ctx.strokeRect(-sq / 2, -sq / 2, sq, sq);

  // 8 Chinese lattice fret spokes & corner bat-wing knots
  ctx.strokeStyle = accent;
  ctx.lineWidth = 1;
  for (let i = 0; i < 8; i++) {
    ctx.save();
    ctx.rotate((i * Math.PI) / 4);
    ctx.beginPath();
    ctx.moveTo(0, -radius * 0.44);
    ctx.lineTo(0, -radius * 0.84);
    ctx.moveTo(-radius * 0.11, -radius * 0.64);
    ctx.lineTo(radius * 0.11, -radius * 0.64);
    ctx.stroke();
    ctx.restore();
  }
  ctx.restore();
}

function drawIslamicRosette(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  radius: number,
  primary: string,
  accent: string,
) {
  ctx.save();
  ctx.translate(cx, cy);
  ctx.strokeStyle = primary;
  ctx.lineWidth = 1.1;

  // Outer frame rings
  ctx.beginPath();
  ctx.arc(0, 0, radius, 0, Math.PI * 2);
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(0, 0, radius * 0.86, 0, Math.PI * 2);
  ctx.stroke();

  // Overlapping Rub-el-Hizb rings (12-fold symmetry)
  const sq = radius * 1.14;
  const half = sq / 2;
  for (let i = 0; i < 3; i++) {
    ctx.save();
    ctx.rotate((i * Math.PI) / 6);
    ctx.strokeRect(-half, -half, sq, sq);
    ctx.restore();
  }

  // Inner pointed rosette petals + gold vertices
  ctx.strokeStyle = accent;
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let i = 0; i < 12; i++) {
    const angle = (i * Math.PI) / 6;
    const nextAngle = ((i + 1) * Math.PI) / 6;
    const midAngle = (angle + nextAngle) / 2;
    const rOuter = radius * 0.72;
    const rInner = radius * 0.34;
    if (i === 0) {
      ctx.moveTo(Math.cos(angle) * rOuter, Math.sin(angle) * rOuter);
    }
    ctx.lineTo(Math.cos(midAngle) * rInner, Math.sin(midAngle) * rInner);
    ctx.lineTo(Math.cos(nextAngle) * rOuter, Math.sin(nextAngle) * rOuter);
  }
  ctx.stroke();

  ctx.beginPath();
  ctx.arc(0, 0, radius * 0.18, 0, Math.PI * 2);
  ctx.stroke();
  ctx.restore();
}

function drawCrescentStar(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  radius: number,
  color: string,
) {
  ctx.save();
  ctx.translate(cx, cy);
  ctx.fillStyle = color;
  ctx.beginPath();
  ctx.arc(0, 0, radius, 0.35 * Math.PI, 1.65 * Math.PI, false);
  ctx.arc(radius * 0.32, 0, radius * 0.78, 1.55 * Math.PI, 0.45 * Math.PI, true);
  ctx.fill();

  // Companion 5-point star
  const sx = radius * 0.45;
  const sy = -radius * 0.08;
  const sr = radius * 0.24;
  ctx.beginPath();
  for (let i = 0; i <= 10; i++) {
    const rr = (i % 10) % 2 === 0 ? sr : sr * 0.42;
    const a = ((i % 10) * Math.PI) / 5 - Math.PI / 2;
    const px = sx + Math.cos(a) * rr;
    const py = sy + Math.sin(a) * rr;
    if (i === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  }
  ctx.fill();
  ctx.restore();
}

function drawKolamMandala(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  radius: number,
  primary: string,
  secondary: string,
) {
  ctx.save();
  ctx.translate(cx, cy);
  ctx.lineWidth = 1.05;

  // Inner lotus core
  ctx.strokeStyle = primary;
  ctx.beginPath();
  ctx.arc(0, 0, radius * 0.2, 0, Math.PI * 2);
  ctx.stroke();

  // 8 primary lotus petals
  for (let i = 0; i < 8; i++) {
    ctx.rotate(Math.PI / 4);
    ctx.beginPath();
    ctx.moveTo(0, -radius * 0.22);
    ctx.quadraticCurveTo(radius * 0.19, -radius * 0.46, 0, -radius * 0.68);
    ctx.quadraticCurveTo(-radius * 0.19, -radius * 0.46, 0, -radius * 0.22);
    ctx.stroke();
  }

  // 16 outer scallop arches + traditional pulli dots
  ctx.strokeStyle = secondary;
  ctx.fillStyle = primary;
  for (let i = 0; i < 16; i++) {
    ctx.rotate(Math.PI / 8);
    ctx.beginPath();
    ctx.moveTo(-radius * 0.16, -radius * 0.72);
    ctx.quadraticCurveTo(0, -radius * 0.96, radius * 0.16, -radius * 0.72);
    ctx.stroke();

    ctx.beginPath();
    ctx.arc(0, -radius * 0.97, Math.max(1.4, radius * 0.022), 0, Math.PI * 2);
    ctx.fill();
  }

  ctx.beginPath();
  ctx.arc(0, 0, radius * 0.72, 0, Math.PI * 2);
  ctx.stroke();
  ctx.restore();
}

function drawDiyaFlameSprite(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  radius: number,
  isDark: boolean,
) {
  ctx.save();
  ctx.translate(cx, cy);
  const halo = ctx.createRadialGradient(0, 0, radius * 0.08, 0, 0, radius);
  if (isDark) {
    halo.addColorStop(0, '#fef9c3');
    halo.addColorStop(0.38, 'rgba(251, 191, 36, 0.62)');
    halo.addColorStop(0.75, 'rgba(249, 115, 22, 0.22)');
    halo.addColorStop(1, 'rgba(249, 115, 22, 0)');
  } else {
    halo.addColorStop(0, '#f59e0b');
    halo.addColorStop(0.45, 'rgba(217, 119, 6, 0.36)');
    halo.addColorStop(1, 'rgba(154, 52, 18, 0)');
  }
  ctx.fillStyle = halo;
  ctx.beginPath();
  ctx.arc(0, 0, radius, 0, Math.PI * 2);
  ctx.fill();

  // Inner teardrop diya flame
  ctx.fillStyle = isDark ? '#fffbeb' : '#fbbf24';
  ctx.beginPath();
  ctx.moveTo(0, -radius * 0.42);
  ctx.quadraticCurveTo(radius * 0.24, -radius * 0.04, 0, radius * 0.28);
  ctx.quadraticCurveTo(-radius * 0.24, -radius * 0.04, 0, -radius * 0.42);
  ctx.fill();
  ctx.restore();
}

interface SpriteEntry {
  canvas: HTMLCanvasElement;
  logicalSize: number;
}

interface SpriteBank {
  christmas?: {
    bokeh: [SpriteEntry, SpriteEntry, SpriteEntry];
    crystal: SpriteEntry;
    crystalBold: SpriteEntry;
    glint: SpriteEntry;
  };
  newYear?: {
    goldOrb: SpriteEntry;
    indigoOrb: SpriteEntry;
    goldStar8: SpriteEntry;
    indigoStar8: SpriteEntry;
    glint: SpriteEntry;
  };
  cny?: {
    lantern: SpriteEntry;
    blossomCrimson: SpriteEntry;
    blossomGold: SpriteEntry;
    ember: SpriteEntry;
    medallion: SpriteEntry;
  };
  hariRaya?: {
    rosette: SpriteEntry;
    crescent: SpriteEntry;
    gem: SpriteEntry;
    pelita: SpriteEntry;
  };
  deepavali?: {
    diya: SpriteEntry;
    mandala: SpriteEntry;
  };
}

function releaseSpriteBank(sprites: SpriteBank | null): void {
  if (!sprites) return;
  const zeroEntry = (entry: SpriteEntry) => {
    entry.canvas.width = 0;
    entry.canvas.height = 0;
  };
  if (sprites.christmas) {
    sprites.christmas.bokeh.forEach(zeroEntry);
    zeroEntry(sprites.christmas.crystal);
    zeroEntry(sprites.christmas.crystalBold);
    zeroEntry(sprites.christmas.glint);
  }
  if (sprites.newYear) {
    zeroEntry(sprites.newYear.goldOrb);
    zeroEntry(sprites.newYear.indigoOrb);
    zeroEntry(sprites.newYear.goldStar8);
    zeroEntry(sprites.newYear.indigoStar8);
    zeroEntry(sprites.newYear.glint);
  }
  if (sprites.cny) {
    zeroEntry(sprites.cny.lantern);
    zeroEntry(sprites.cny.blossomCrimson);
    zeroEntry(sprites.cny.blossomGold);
    zeroEntry(sprites.cny.ember);
    zeroEntry(sprites.cny.medallion);
  }
  if (sprites.hariRaya) {
    zeroEntry(sprites.hariRaya.rosette);
    zeroEntry(sprites.hariRaya.crescent);
    zeroEntry(sprites.hariRaya.gem);
    zeroEntry(sprites.hariRaya.pelita);
  }
  if (sprites.deepavali) {
    zeroEntry(sprites.deepavali.diya);
    zeroEntry(sprites.deepavali.mandala);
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
    const radii = [2.6, 5.2, 8.2] as const;
    const bokeh = radii.map((r) =>
      makeOffscreenSprite(r * 2 + 4, dpr, (octx, c) => {
        const grad = octx.createRadialGradient(
          c - r * 0.28,
          c - r * 0.28,
          r * 0.08,
          c,
          c,
          r,
        );
        if (isDark) {
          grad.addColorStop(0, '#ffffff');
          grad.addColorStop(0.5, 'rgba(219, 234, 254, 0.72)');
          grad.addColorStop(1, 'rgba(147, 197, 253, 0)');
        } else {
          grad.addColorStop(0, '#f0f7ff');
          grad.addColorStop(0.55, 'rgba(147, 197, 253, 0.65)');
          grad.addColorStop(1, 'rgba(71, 118, 170, 0)');
        }
        octx.fillStyle = grad;
        octx.beginPath();
        octx.arc(c, c, r, 0, Math.PI * 2);
        octx.fill();
      }),
    );
    const crystalColor = isDark ? '#e0f2fe' : '#1e40af';
    const crystal = makeOffscreenSprite(36, dpr, (octx, c) => {
      drawDendriticSnowflake(octx, c, c, 15, crystalColor, 1.15);
    });
    const crystalBold = makeOffscreenSprite(44, dpr, (octx, c) => {
      drawDendriticSnowflake(octx, c, c, 19, isDark ? '#bae6fd' : '#14532d', 1.35);
    });
    const glint = makeOffscreenSprite(24, dpr, (octx, c) => {
      drawEightPointStarburst(
        octx,
        c,
        c,
        10,
        isDark ? '#fef08a' : '#d97706',
        isDark ? 'rgba(250, 204, 21, 0.3)' : 'rgba(217, 119, 6, 0.25)',
      );
    });
    if (bokeh[0] && bokeh[1] && bokeh[2] && crystal && crystalBold && glint) {
      return {
        christmas: {
          bokeh: [bokeh[0], bokeh[1], bokeh[2]],
          crystal,
          crystalBold,
          glint,
        },
      };
    }
    return null;
  }

  if (theme === 'new_year') {
    const goldColor = isDark ? '#fef08a' : '#b48224';
    const goldOuter = isDark ? 'rgba(230, 198, 117, 0.42)' : 'rgba(180, 130, 36, 0.28)';
    const indigoColor = isDark ? '#c7d2fe' : '#4338ca';
    const indigoOuter = isDark ? 'rgba(129, 140, 248, 0.36)' : 'rgba(67, 56, 202, 0.24)';
    const paintOrb = (inner: string, outer: string) =>
      makeOffscreenSprite(18, dpr, (octx, c) => {
        const grad = octx.createRadialGradient(c, c, 0.6, c, c, 7);
        grad.addColorStop(0, inner);
        grad.addColorStop(0.55, outer);
        grad.addColorStop(1, 'rgba(0, 0, 0, 0)');
        octx.fillStyle = grad;
        octx.beginPath();
        octx.arc(c, c, 7, 0, Math.PI * 2);
        octx.fill();
      });
    const goldOrb = paintOrb(goldColor, goldOuter);
    const indigoOrb = paintOrb(indigoColor, indigoOuter);
    const goldStar8 = makeOffscreenSprite(36, dpr, (octx, c) => {
      drawEightPointStarburst(octx, c, c, 16, goldColor, goldOuter);
    });
    const indigoStar8 = makeOffscreenSprite(36, dpr, (octx, c) => {
      drawEightPointStarburst(octx, c, c, 16, indigoColor, indigoOuter);
    });
    const glint = makeOffscreenSprite(24, dpr, (octx, c) => {
      drawEightPointStarburst(octx, c, c, 9.5, goldColor, goldOuter);
    });
    if (goldOrb && indigoOrb && goldStar8 && indigoStar8 && glint) {
      return { newYear: { goldOrb, indigoOrb, goldStar8, indigoStar8, glint } };
    }
    return null;
  }

  if (theme === 'chinese_new_year') {
    const lantern = makeOffscreenSprite(140, dpr, (octx, c) => {
      drawSilkLantern(octx, c, c, 44, isDark);
    });
    const blossomCrimson = makeOffscreenSprite(32, dpr, (octx, c) => {
      drawPlumBlossom(
        octx,
        c,
        c,
        13,
        isDark ? 'rgba(251, 113, 133, 0.92)' : 'rgba(190, 18, 60, 0.72)',
        isDark ? '#fde047' : '#d97706',
      );
    });
    const blossomGold = makeOffscreenSprite(32, dpr, (octx, c) => {
      drawPlumBlossom(
        octx,
        c,
        c,
        13,
        isDark ? 'rgba(253, 224, 71, 0.88)' : 'rgba(217, 119, 6, 0.65)',
        isDark ? '#fca5a5' : '#991b1b',
      );
    });
    const ember = makeOffscreenSprite(20, dpr, (octx, c) => {
      const grad = octx.createRadialGradient(c, c, 0.6, c, c, 8);
      grad.addColorStop(0, isDark ? '#fef08a' : '#f59e0b');
      grad.addColorStop(0.5, isDark ? 'rgba(251, 191, 36, 0.45)' : 'rgba(217, 119, 6, 0.25)');
      grad.addColorStop(1, 'rgba(185, 28, 28, 0)');
      octx.fillStyle = grad;
      octx.beginPath();
      octx.arc(c, c, 8, 0, Math.PI * 2);
      octx.fill();
    });
    const medallion = makeOffscreenSprite(220, dpr, (octx, c) => {
      drawChineseMedallion(
        octx,
        c,
        c,
        96,
        isDark ? '#fbbf24' : '#991b1b',
        isDark ? '#ef4444' : '#b45309',
      );
    });
    if (lantern && blossomCrimson && blossomGold && ember && medallion) {
      return { cny: { lantern, blossomCrimson, blossomGold, ember, medallion } };
    }
    return null;
  }

  if (theme === 'hari_raya') {
    const emerald = isDark ? '#34d399' : '#047857';
    const gold = isDark ? '#e6c675' : '#b48224';
    const rosette = makeOffscreenSprite(240, dpr, (octx, c) => {
      drawIslamicRosette(octx, c, c, 106, emerald, gold);
    });
    const crescent = makeOffscreenSprite(36, dpr, (octx, c) => {
      drawCrescentStar(octx, c, c, 12, gold);
    });
    const gem = makeOffscreenSprite(28, dpr, (octx, c) => {
      drawEightPointStarburst(
        octx,
        c,
        c,
        11,
        emerald,
        isDark ? 'rgba(52, 211, 153, 0.35)' : 'rgba(4, 120, 87, 0.22)',
      );
    });
    const pelita = makeOffscreenSprite(24, dpr, (octx, c) => {
      const grad = octx.createRadialGradient(c, c, 0.8, c, c, 9.5);
      grad.addColorStop(0, isDark ? '#fef3c7' : '#d97706');
      grad.addColorStop(0.5, isDark ? 'rgba(230, 198, 117, 0.45)' : 'rgba(180, 130, 36, 0.25)');
      grad.addColorStop(1, 'rgba(4, 120, 87, 0)');
      octx.fillStyle = grad;
      octx.beginPath();
      octx.arc(c, c, 9.5, 0, Math.PI * 2);
      octx.fill();
    });
    if (rosette && crescent && gem && pelita) {
      return { hariRaya: { rosette, crescent, gem, pelita } };
    }
    return null;
  }

  const diya = makeOffscreenSprite(40, dpr, (octx, c) => {
    drawDiyaFlameSprite(octx, c, c, 17, isDark);
  });
  const mandala = makeOffscreenSprite(240, dpr, (octx, c) => {
    drawKolamMandala(
      octx,
      c,
      c,
      108,
      isDark ? '#fbbf24' : '#b45309',
      isDark ? '#fb923c' : '#9a3412',
    );
  });
  if (diya && mandala) {
    return { deepavali: { diya, mandala } };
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
        f.angle += f.spin * dt;
        if (f.y - f.r * 2 > height) {
          f.y = -f.r * 2.5;
          f.x = (((f.x + width * 0.13) % width) + width) % width;
        }
      }
      const x = f.x + Math.sin(elapsedSec * f.swayFreq + f.phase) * f.swayAmp;
      const y = f.y;
      if (atlas) {
        if (f.kind === 'bokeh') {
          const sprite = atlas.bokeh[f.layer];
          const size = f.r * 2.15;
          ctx.globalAlpha = f.alpha;
          ctx.drawImage(sprite.canvas, x - size / 2, y - size / 2, size, size);
        } else {
          const sprite =
            f.kind === 'glint'
              ? atlas.glint
              : f.kind === 'crystal_bold'
                ? atlas.crystalBold
                : atlas.crystal;
          const size = f.r * (f.kind === 'glint' ? 3.2 : 2.9);
          ctx.save();
          ctx.globalAlpha = f.alpha;
          ctx.translate(x, y);
          ctx.rotate(f.angle);
          ctx.drawImage(sprite.canvas, -size / 2, -size / 2, size, size);
          ctx.restore();
        }
      } else {
        drawDendriticSnowflake(
          ctx,
          x,
          y,
          f.r,
          isDark ? '#e0f2fe' : '#1e40af',
          1,
        );
      }
    }
    ctx.globalAlpha = 1;
    return;
  }

  if (scene.kind === 'new_year') {
    const goldColor = isDark ? '#fde68a' : '#b48224';
    const atlas = sprites?.newYear;

    // Layered firework shimmer bursts around outer corners
    for (const bloom of scene.blooms) {
      if (animate) {
        bloom.age = (bloom.age + dt) % bloom.duration;
      }
      const progress = bloom.age / bloom.duration;
      const radius = 10 + progress * bloom.maxRadius;
      const alpha = (1 - progress) * (isDark ? 0.32 : 0.24);
      const bx = width * bloom.xFrac;
      const by = height * bloom.yFrac;

      ctx.save();
      ctx.globalAlpha = alpha;
      ctx.strokeStyle = goldColor;
      ctx.lineWidth = 1;
      for (let i = 0; i < bloom.rays; i++) {
        const a = (i * Math.PI * 2) / bloom.rays;
        const innerR = radius * 0.42;
        ctx.beginPath();
        ctx.moveTo(bx + Math.cos(a) * innerR, by + Math.sin(a) * innerR);
        ctx.lineTo(bx + Math.cos(a) * radius, by + Math.sin(a) * radius);
        ctx.stroke();
      }
      ctx.globalAlpha = alpha * 0.6;
      ctx.beginPath();
      ctx.arc(bx, by, radius * 0.68, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }

    for (const s of scene.sparks) {
      if (animate) {
        s.y -= s.speed * dt;
        s.x += s.drift * dt;
        if (s.y + s.r * 2 < 0) s.y = height + s.r * 2;
        if (s.x < -10) s.x = width + 10;
        if (s.x > width + 10) s.x = -10;
      }
      const pulse = 0.52 + 0.48 * Math.sin(elapsedSec * s.twinkle + s.phase);
      const alpha = (isDark ? 0.76 : 0.62) * pulse;
      if (atlas) {
        const sprite =
          s.kind === 'star8'
            ? s.gold
              ? atlas.goldStar8
              : atlas.indigoStar8
            : s.kind === 'glint'
              ? atlas.glint
              : s.gold
                ? atlas.goldOrb
                : atlas.indigoOrb;
        const size = s.kind === 'orb' ? s.r * 3.8 : s.r * 6.8;
        ctx.globalAlpha = alpha;
        ctx.drawImage(sprite.canvas, s.x - size / 2, s.y - size / 2, size, size);
      } else {
        drawEightPointStarburst(
          ctx,
          s.x,
          s.y,
          s.r * 3,
          goldColor,
          'rgba(230, 198, 117, 0.25)',
        );
      }
    }
    ctx.globalAlpha = 1;
    return;
  }

  if (scene.kind === 'chinese_new_year') {
    const atlas = sprites?.cny;
    if (animate) {
      scene.medallion.angle += scene.medallion.spin * dt;
    }
    if (atlas) {
      const mSize = scene.medallion.radius * 2.2;
      ctx.save();
      ctx.globalAlpha = isDark ? scene.medallion.alpha : scene.medallion.alpha * 0.85;
      ctx.translate(width * scene.medallion.xFrac, height * scene.medallion.yFrac);
      ctx.rotate(scene.medallion.angle);
      ctx.drawImage(atlas.medallion.canvas, -mSize / 2, -mSize / 2, mSize, mSize);
      ctx.restore();
    }

    for (const lantern of scene.lanterns) {
      const swayAngle = Math.sin(elapsedSec * 0.95 + lantern.phase) * 0.055;
      if (atlas) {
        const size = 112 * lantern.scale;
        ctx.save();
        ctx.globalAlpha = isDark ? lantern.alpha : lantern.alpha * 0.82;
        ctx.translate(width * lantern.xFrac, height * lantern.yFrac);
        ctx.rotate(swayAngle);
        ctx.drawImage(atlas.lantern.canvas, -size / 2, -size / 2, size, size);
        ctx.restore();
      } else {
        drawSilkLantern(ctx, width * lantern.xFrac, height * lantern.yFrac, 36, isDark);
      }
    }

    for (const item of scene.items) {
      if (animate) {
        item.y += item.kind === 'blossom' ? item.speedY * dt : -item.speedY * dt;
        item.angle += item.spin * dt;
        if (item.kind === 'blossom' && item.y > height + 24) {
          item.y = -24;
          item.x = (((item.x + width * 0.17) % width) + width) % width;
        } else if (item.kind === 'ember' && item.y < -16) {
          item.y = height + 16;
        }
      }
      const x = item.x + Math.sin(elapsedSec * item.swayFreq + item.phase) * item.swayAmp;
      const breathe = 0.72 + 0.28 * Math.sin(elapsedSec * 1.4 + item.phase);
      if (atlas) {
        if (item.kind === 'blossom') {
          const sprite = item.phase > Math.PI ? atlas.blossomCrimson : atlas.blossomGold;
          const size = item.size * 2.2;
          ctx.save();
          ctx.globalAlpha = item.alpha * breathe;
          ctx.translate(x, item.y);
          ctx.rotate(item.angle);
          ctx.drawImage(sprite.canvas, -size / 2, -size / 2, size, size);
          ctx.restore();
        } else {
          const size = item.size * 4.2;
          ctx.globalAlpha = item.alpha * breathe;
          ctx.drawImage(atlas.ember.canvas, x - size / 2, item.y - size / 2, size, size);
        }
      } else {
        drawPlumBlossom(
          ctx,
          x,
          item.y,
          item.size,
          isDark ? '#fb7185' : '#be123c',
          '#fbbf24',
        );
      }
    }
    ctx.globalAlpha = 1;
    return;
  }

  if (scene.kind === 'hari_raya') {
    const emerald = isDark ? '#34d399' : '#047857';
    const gold = isDark ? '#e6c675' : '#b48224';
    const atlas = sprites?.hariRaya;

    for (const corner of scene.corners) {
      if (animate) {
        corner.angle += corner.spin * dt;
      }
      if (atlas) {
        const size = corner.radius * 2.2;
        ctx.save();
        ctx.globalAlpha = isDark ? corner.alpha : corner.alpha * 0.85;
        ctx.translate(width * corner.xFrac, height * corner.yFrac);
        ctx.rotate(corner.angle);
        ctx.drawImage(atlas.rosette.canvas, -size / 2, -size / 2, size, size);
        ctx.restore();
      } else {
        drawIslamicRosette(
          ctx,
          width * corner.xFrac,
          height * corner.yFrac,
          corner.radius,
          emerald,
          gold,
        );
      }
    }

    for (const item of scene.items) {
      if (animate) {
        item.y -= item.speedY * dt;
        item.x += item.speedX * dt;
        item.angle += item.spin * dt;
        if (item.y < -20) item.y = height + 20;
        if (item.x < -20) item.x = width + 20;
        if (item.x > width + 20) item.x = -20;
      }
      const breathe = 0.72 + 0.28 * Math.sin(elapsedSec * 1.15 + item.phase);
      if (atlas) {
        const alpha = item.alpha * breathe;
        if (item.kind === 'pelita') {
          const size = item.size * 4.2;
          ctx.globalAlpha = alpha;
          ctx.drawImage(atlas.pelita.canvas, item.x - size / 2, item.y - size / 2, size, size);
        } else {
          const sprite = item.kind === 'crescent' ? atlas.crescent : atlas.gem;
          const size = item.size * 2.2;
          ctx.save();
          ctx.globalAlpha = alpha;
          ctx.translate(item.x, item.y);
          ctx.rotate(item.kind === 'crescent' ? Math.sin(item.phase + elapsedSec * 0.4) * 0.14 : item.angle);
          ctx.drawImage(sprite.canvas, -size / 2, -size / 2, size, size);
          ctx.restore();
        }
      } else {
        drawCrescentStar(ctx, item.x, item.y, item.size, gold);
      }
    }
    ctx.globalAlpha = 1;
    return;
  }

  const atlas = sprites?.deepavali;
  for (const lotus of scene.lotuses) {
    if (animate) {
      lotus.angle += lotus.spin * dt;
    }
    const lotusAlpha = isDark ? lotus.alpha : lotus.alpha * 0.88;
    if (atlas) {
      const size = lotus.radius * 2.2;
      ctx.save();
      ctx.globalAlpha = lotusAlpha;
      ctx.translate(width * lotus.xFrac, height * lotus.yFrac);
      ctx.rotate(lotus.angle);
      ctx.drawImage(atlas.mandala.canvas, -size / 2, -size / 2, size, size);
      ctx.restore();
    } else {
      drawKolamMandala(
        ctx,
        width * lotus.xFrac,
        height * lotus.yFrac,
        lotus.radius,
        isDark ? '#fbbf24' : '#b45309',
        isDark ? '#fb923c' : '#9a3412',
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
    const flicker = 0.76 + 0.24 * Math.sin(elapsedSec * 2.2 + orb.phase);
    const outerR = orb.r * 3.0;
    if (atlas) {
      const size = outerR * 2.4;
      ctx.globalAlpha = orb.alpha * flicker;
      ctx.drawImage(atlas.diya.canvas, x - size / 2, orb.y - size / 2, size, size);
    } else {
      drawDiyaFlameSprite(ctx, x, orb.y, outerR, isDark);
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
