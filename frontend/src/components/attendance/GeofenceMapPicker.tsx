import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Crosshair, Maximize2, ZoomIn, ZoomOut } from 'lucide-react';
import type { CompanyLocation } from '@/api/geofence';

interface GeofenceMapPickerProps {
  latitude: number | null;
  longitude: number | null;
  radiusMeters: number;
  existingLocations?: CompanyLocation[];
  editingId?: string;
  onChange: (lat: number, lng: number) => void;
  onRadiusChange?: (radiusMeters: number) => void;
}

const WIDTH = 480;
const HEIGHT = 260;
const DEFAULT_LAT = 3.139;
const DEFAULT_LNG = 101.6869;

function clamp(val: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, val));
}

function metersPerDegreeLng(lat: number): number {
  return Math.max(10_000, 111_320 * Math.cos((lat * Math.PI) / 180));
}

export function GeofenceMapPicker({
  latitude,
  longitude,
  radiusMeters,
  existingLocations = [],
  editingId,
  onChange,
  onRadiusChange,
}: GeofenceMapPickerProps) {
  const { t } = useTranslation();
  const svgRef = useRef<SVGSVGElement>(null);

  const safeLat = latitude !== null && Number.isFinite(latitude) ? clamp(latitude, -85, 85) : DEFAULT_LAT;
  const safeLng = longitude !== null && Number.isFinite(longitude) ? clamp(longitude, -180, 180) : DEFAULT_LNG;
  const safeRadius = Number.isFinite(radiusMeters) ? clamp(radiusMeters, 10, 10000) : 200;

  // Viewport spans roughly 5x the selected radius horizontally unless user zooms.
  const [metersPerPx, setMetersPerPx] = useState<number>(() => Math.max(1, (safeRadius * 4) / WIDTH));
  const [viewCenter, setViewCenter] = useState<{ lat: number; lng: number }>({
    lat: safeLat,
    lng: safeLng,
  });
  const [dragging, setDragging] = useState(false);

  const mPerDegLat = 111_320;
  const mPerDegLng = metersPerDegreeLng(viewCenter.lat);

  const project = (lat: number, lng: number) => {
    const dxMeters = (lng - viewCenter.lng) * mPerDegLng;
    const dyMeters = (viewCenter.lat - lat) * mPerDegLat;
    return {
      x: WIDTH / 2 + dxMeters / metersPerPx,
      y: HEIGHT / 2 + dyMeters / metersPerPx,
    };
  };

  const unproject = (pxX: number, pxY: number) => {
    const dxMeters = (pxX - WIDTH / 2) * metersPerPx;
    const dyMeters = (HEIGHT / 2 - pxY) * metersPerPx;
    const lat = clamp(viewCenter.lat + dyMeters / mPerDegLat, -89.999999, 89.999999);
    const lng = clamp(viewCenter.lng + dxMeters / mPerDegLng, -179.999999, 179.999999);
    return {
      lat: Number(lat.toFixed(6)),
      lng: Number(lng.toFixed(6)),
    };
  };

  const pointFromPointerEvent = (clientX: number, clientY: number) => {
    const rect = svgRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0) return null;
    const svgX = ((clientX - rect.left) / rect.width) * WIDTH;
    const svgY = ((clientY - rect.top) / rect.height) * HEIGHT;
    return unproject(svgX, svgY);
  };

  const centerPin = project(safeLat, safeLng);
  const radiusPx = clamp(safeRadius / metersPerPx, 4, WIDTH * 1.5);
  const scaleMeters = Math.round(metersPerPx * 80);

  return (
    <div className="space-y-2 rounded-xl border border-[var(--border)] bg-[var(--card)] p-3">
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
        <span className="font-medium text-[var(--foreground)]">
          {t('attendance.geofence.mapTitle')}
        </span>
        <div className="flex items-center gap-1">
            <button
              type="button"
              aria-label={t('attendance.geofence.mapZoomIn')}
              onClick={() => setMetersPerPx((m) => Math.max(0.5, m / 1.5))}
              className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 flex items-center justify-center rounded-md border border-[var(--border)] text-[var(--foreground)] hover:bg-[var(--surface-subtle)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
            >
              <ZoomIn className="w-3.5 h-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              aria-label={t('attendance.geofence.mapZoomOut')}
              onClick={() => setMetersPerPx((m) => Math.min(200, m * 1.5))}
              className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 flex items-center justify-center rounded-md border border-[var(--border)] text-[var(--foreground)] hover:bg-[var(--surface-subtle)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
            >
              <ZoomOut className="w-3.5 h-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              aria-label={t('attendance.geofence.mapFit')}
              onClick={() => {
                setViewCenter({ lat: safeLat, lng: safeLng });
                setMetersPerPx(Math.max(1, (safeRadius * 4) / WIDTH));
              }}
              className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 flex items-center justify-center rounded-md border border-[var(--border)] text-[var(--foreground)] hover:bg-[var(--surface-subtle)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
            >
              <Maximize2 className="w-3.5 h-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              aria-label={t('attendance.geofence.mapRecenter')}
              onClick={() => setViewCenter({ lat: safeLat, lng: safeLng })}
              className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 flex items-center justify-center rounded-md border border-[var(--border)] text-[var(--foreground)] hover:bg-[var(--surface-subtle)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
            >
              <Crosshair className="w-3.5 h-3.5" aria-hidden="true" />
            </button>
        </div>
      </div>

      <svg
        ref={svgRef}
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        role="application"
        tabIndex={0}
        aria-label={t('attendance.geofence.mapAria')}
        onKeyDown={(e) => {
          const stepDeg = (metersPerPx * 10) / mPerDegLat;
          if (e.key === 'ArrowUp') {
            e.preventDefault();
            onChange(Number(clamp(safeLat + stepDeg, -89.999999, 89.999999).toFixed(6)), safeLng);
          } else if (e.key === 'ArrowDown') {
            e.preventDefault();
            onChange(Number(clamp(safeLat - stepDeg, -89.999999, 89.999999).toFixed(6)), safeLng);
          } else if (e.key === 'ArrowLeft') {
            e.preventDefault();
            onChange(safeLat, Number(clamp(safeLng - stepDeg, -179.999999, 179.999999).toFixed(6)));
          } else if (e.key === 'ArrowRight') {
            e.preventDefault();
            onChange(safeLat, Number(clamp(safeLng + stepDeg, -179.999999, 179.999999).toFixed(6)));
          }
        }}
        onPointerDown={(e) => {
          setDragging(true);
          const pt = pointFromPointerEvent(e.clientX, e.clientY);
          if (pt) onChange(pt.lat, pt.lng);
        }}
        onPointerMove={(e) => {
          if (!dragging) return;
          const pt = pointFromPointerEvent(e.clientX, e.clientY);
          if (pt) onChange(pt.lat, pt.lng);
        }}
        onPointerUp={() => setDragging(false)}
        onPointerLeave={() => setDragging(false)}
        className="w-full h-56 rounded-lg border border-[var(--border)] bg-[var(--surface-subtle)] cursor-crosshair select-none touch-none focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
      >
        <defs>
          <pattern id="gf-grid" width="40" height="40" patternUnits="userSpaceOnUse">
            <path
              d="M 40 0 L 0 0 0 40"
              fill="none"
              stroke="currentColor"
              strokeOpacity="0.1"
              strokeWidth="1"
            />
          </pattern>
        </defs>
        <rect width={WIDTH} height={HEIGHT} fill="url(#gf-grid)" className="text-[var(--muted-foreground)]" />

        {/* Existing company geofence overlays */}
        {existingLocations
          .filter((l) => l.id !== editingId)
          .map((loc) => {
            const p = project(loc.latitude, loc.longitude);
            const r = clamp(loc.radius_meters / metersPerPx, 3, WIDTH);
            return (
              <g key={loc.id} opacity={0.55}>
                <circle
                  cx={p.x}
                  cy={p.y}
                  r={r}
                  fill="none"
                  stroke="#64748b"
                  strokeDasharray="4 3"
                  strokeWidth="1.25"
                />
                <circle cx={p.x} cy={p.y} r="3.5" fill="#64748b" />
              </g>
            );
          })}

        {/* Active geofence circle & pin */}
        <circle
          cx={centerPin.x}
          cy={centerPin.y}
          r={radiusPx}
          fill="#0284c7"
          fillOpacity="0.16"
          stroke="#0284c7"
          strokeWidth="2"
        />
        <circle cx={centerPin.x} cy={centerPin.y} r="6" fill="#0284c7" stroke="#ffffff" strokeWidth="2" />

        {/* Scale bar + North marker */}
        <g transform="translate(12, 236)" className="text-[var(--foreground)]">
          <line x1="0" y1="0" x2="80" y2="0" stroke="currentColor" strokeWidth="2" />
          <line x1="0" y1="-4" x2="0" y2="4" stroke="currentColor" strokeWidth="1.5" />
          <line x1="80" y1="-4" x2="80" y2="4" stroke="currentColor" strokeWidth="1.5" />
          <text x="86" y="4" fontSize="10" fill="currentColor">
            {scaleMeters >= 1000 ? `${(scaleMeters / 1000).toFixed(1)} km` : `${scaleMeters} m`}
          </text>
        </g>
        <g transform={`translate(${WIDTH - 24}, 22)`} className="text-[var(--muted-foreground)]">
          <text x="0" y="0" textAnchor="middle" fontSize="11" fontWeight="700" fill="currentColor">
            N
          </text>
        </g>
      </svg>

      <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--muted-foreground)] tabular-nums">
        <span>
          {t('attendance.geofence.coords', {
            lat: safeLat.toFixed(6),
            lng: safeLng.toFixed(6),
            radius: safeRadius,
          })}
        </span>
        {onRadiusChange && (
          <input
            type="range"
            min={10}
            max={2000}
            step={10}
            value={clamp(safeRadius, 10, 2000)}
            aria-label={t('attendance.geofence.radius')}
            onChange={(e) => onRadiusChange(Number(e.target.value))}
            className="w-32 accent-[var(--accent-1)]"
          />
        )}
      </div>
    </div>
  );
}
