import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  MapPin, Plus, Trash2, CheckCircle2, AlertCircle, Shield, Pencil, RefreshCw,
} from 'lucide-react';
import {
  listLocations, createLocation, updateLocation, deleteLocation,
  getGeofenceMode, setGeofenceMode,
  type CompanyLocation,
} from '@/api/geofence';
import { useConfirm } from '@/lib/confirm';
import { getErrorMessage } from '@/lib/utils';
import type { TFunction } from 'i18next';
import { Skeleton } from '@/components/ui/Skeleton';
import { EmptyState } from '@/components/ui/EmptyState';
import { GeofenceMapPicker } from './GeofenceMapPicker';

const MODE_VALUES = ['none', 'warn', 'enforce'] as const;

function modeLabel(mode: string, t: TFunction) {
  return t(`attendance.geofence.modes.${mode}.label`, { defaultValue: mode });
}
function modeDesc(mode: string, t: TFunction) {
  return t(`attendance.geofence.modes.${mode}.desc`, { defaultValue: '' });
}

function validateLocationCoords(
  latStr: string,
  lngStr: string,
  radiusStr: string,
  t: TFunction,
): { latitude: number; longitude: number; radius_meters: number } | { error: string } {
  const latitude = Number(latStr.trim());
  const longitude = Number(lngStr.trim());
  if (
    !latStr.trim() ||
    !lngStr.trim() ||
    !Number.isFinite(latitude) ||
    !Number.isFinite(longitude) ||
    latitude < -90 ||
    latitude > 90 ||
    longitude < -180 ||
    longitude > 180
  ) {
    return { error: t('attendance.geofence.invalidCoords') };
  }
  const radius = Number(radiusStr.trim());
  if (!radiusStr.trim() || !Number.isInteger(radius) || radius < 10 || radius > 10000) {
    return { error: t('attendance.geofence.invalidRadius') };
  }
  return { latitude, longitude, radius_meters: radius };
}

function AddLocationForm({
  onClose,
  existingLocations,
}: {
  onClose: () => void;
  existingLocations: CompanyLocation[];
}) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const [form, setForm] = useState({ name: '', latitude: '', longitude: '', radius_meters: '200' });
  const [locating, setLocating] = useState(false);
  const [error, setError] = useState('');

  const mutation = useMutation({
    mutationFn: (payload: { name: string; latitude: number; longitude: number; radius_meters: number }) =>
      createLocation(payload),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['geofence-locations'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-method'] });
      onClose();
    },
    onError: (e: Error & { response?: { data?: { error?: string } } }) => {
      setError(getErrorMessage(e, t('attendance.geofence.addFailed')));
    },
  });

  const handleAdd = () => {
    const validated = validateLocationCoords(form.latitude, form.longitude, form.radius_meters, t);
    if ('error' in validated) {
      setError(validated.error);
      return;
    }
    setError('');
    mutation.mutate({
      name: form.name.trim(),
      ...validated,
    });
  };

  const handleUseCurrentLocation = () => {
    if (typeof navigator === 'undefined' || !navigator.geolocation) {
      setError(t('attendance.geofence.noLocation'));
      return;
    }
    setError('');
    setLocating(true);
    navigator.geolocation.getCurrentPosition(
      (pos) => {
        setLocating(false);
        setForm(p => ({
          ...p,
          latitude: pos.coords.latitude.toFixed(6),
          longitude: pos.coords.longitude.toFixed(6),
        }));
      },
      () => {
        setLocating(false);
        setError(t('attendance.geofence.noLocation'));
      },
      { timeout: 8000 }
    );
  };

  return (
    <div className="surface-panel p-4 space-y-3">
      <div className="flex justify-between items-center">
        <p className="text-sm font-semibold text-[var(--foreground)]">{t('attendance.geofence.addTitle')}</p>
        <button
          type="button"
          onClick={onClose}
          aria-label={t('common.close')}
          className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 flex items-center justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] text-lg leading-none rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
        >
          &times;
        </button>
      </div>
      <input
        placeholder={t('attendance.geofence.namePlaceholder')}
        aria-label={t('attendance.geofence.namePlaceholder')}
        value={form.name}
        onChange={e => setForm(p => ({ ...p, name: e.target.value }))}
        className="form-input"
      />
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
        <input
          placeholder={t('attendance.geofence.latitude')}
          aria-label={t('attendance.geofence.latitude')}
          inputMode="decimal"
          value={form.latitude}
          onChange={e => setForm(p => ({ ...p, latitude: e.target.value }))}
          className="form-input"
        />
        <input
          placeholder={t('attendance.geofence.longitude')}
          aria-label={t('attendance.geofence.longitude')}
          inputMode="decimal"
          value={form.longitude}
          onChange={e => setForm(p => ({ ...p, longitude: e.target.value }))}
          className="form-input"
        />
      </div>
      <button
        type="button"
        onClick={handleUseCurrentLocation}
        disabled={locating}
        className="min-h-11 sm:min-h-8 inline-flex items-center text-xs text-[var(--accent-1)] hover:underline font-medium disabled:opacity-50 rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
      >
        {locating ? t('attendance.geofence.locating') : t('attendance.geofence.useCurrent')}
      </button>
      <div>
        <label className="block text-xs text-[var(--muted-foreground)] mb-1">{t('attendance.geofence.radius')}</label>
        <input
          type="number"
          inputMode="numeric"
          min={10}
          max={10000}
          value={form.radius_meters}
          onChange={e => setForm(p => ({ ...p, radius_meters: e.target.value }))}
          className="form-input !w-full sm:!w-32"
        />
      </div>
      <GeofenceMapPicker
        latitude={form.latitude.trim() ? Number(form.latitude) : null}
        longitude={form.longitude.trim() ? Number(form.longitude) : null}
        radiusMeters={Number(form.radius_meters) || 200}
        existingLocations={existingLocations}
        onChange={(lat, lng) =>
          setForm((p) => ({ ...p, latitude: String(lat), longitude: String(lng) }))
        }
        onRadiusChange={(r) => setForm((p) => ({ ...p, radius_meters: String(r) }))}
      />
      {error && (
        <p role="alert" className="text-sm text-red-600 dark:text-red-400 flex items-center gap-1">
          <AlertCircle className="w-3.5 h-3.5 shrink-0" />{error}
        </p>
      )}
      <div className="flex gap-2">
        <button type="button" onClick={onClose} className="btn-secondary flex-1">
          {t('common.cancel')}
        </button>
        <button
          type="button"
          onClick={handleAdd}
          disabled={!form.name.trim() || !form.latitude.trim() || !form.longitude.trim() || mutation.isPending}
          className="btn-primary flex-1"
        >
          {mutation.isPending ? t('common.adding') : t('common.add')}
        </button>
      </div>
    </div>
  );
}

function LocationRow({
  loc,
  existingLocations,
}: {
  loc: CompanyLocation;
  existingLocations: CompanyLocation[];
}) {
  const { t } = useTranslation();
  const confirmDialog = useConfirm();
  const queryClient = useQueryClient();
  const [editing, setEditing] = useState(false);
  const [form, setForm] = useState({
    name: loc.name,
    latitude: String(loc.latitude),
    longitude: String(loc.longitude),
    radius_meters: String(loc.radius_meters),
  });
  const [error, setError] = useState('');

  const updateMut = useMutation({
    mutationFn: (payload: { name?: string; latitude?: number; longitude?: number; radius_meters?: number; is_active?: boolean }) =>
      updateLocation(loc.id, payload),
    onSuccess: () => {
      setError('');
      setEditing(false);
      void queryClient.invalidateQueries({ queryKey: ['geofence-locations'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-method'] });
    },
    onError: (e) => setError(getErrorMessage(e, t('attendance.geofence.updateFailed'))),
  });

  const handleSave = () => {
    const validated = validateLocationCoords(form.latitude, form.longitude, form.radius_meters, t);
    if ('error' in validated) {
      setError(validated.error);
      return;
    }
    setError('');
    updateMut.mutate({
      name: form.name.trim(),
      ...validated,
    });
  };

  const deleteMut = useMutation({
    mutationFn: () => deleteLocation(loc.id),
    onSuccess: () => {
      setError('');
      void queryClient.invalidateQueries({ queryKey: ['geofence-locations'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-method'] });
    },
    onError: (e) => setError(getErrorMessage(e, t('attendance.geofence.removeFailed'))),
  });

  if (editing) {
    return (
      <div className="py-3 px-1 space-y-2.5">
        <input
          value={form.name}
          onChange={e => setForm(p => ({ ...p, name: e.target.value }))}
          aria-label={t('attendance.geofence.namePlaceholder')}
          className="form-input"
        />
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
          <input
            value={form.latitude}
            onChange={e => setForm(p => ({ ...p, latitude: e.target.value }))}
            aria-label={t('attendance.geofence.latitude')}
            inputMode="decimal"
            className="form-input"
          />
          <input
            value={form.longitude}
            onChange={e => setForm(p => ({ ...p, longitude: e.target.value }))}
            aria-label={t('attendance.geofence.longitude')}
            inputMode="decimal"
            className="form-input"
          />
          <input
            type="number"
            inputMode="numeric"
            min={10}
            max={10000}
            value={form.radius_meters}
            onChange={e => setForm(p => ({ ...p, radius_meters: e.target.value }))}
            aria-label={t('attendance.geofence.radius')}
            className="form-input"
          />
        </div>
        <GeofenceMapPicker
          latitude={form.latitude.trim() ? Number(form.latitude) : null}
          longitude={form.longitude.trim() ? Number(form.longitude) : null}
          radiusMeters={Number(form.radius_meters) || 200}
          existingLocations={existingLocations}
          editingId={loc.id}
          onChange={(lat, lng) =>
            setForm((p) => ({ ...p, latitude: String(lat), longitude: String(lng) }))
          }
          onRadiusChange={(r) => setForm((p) => ({ ...p, radius_meters: String(r) }))}
        />
        {error && (
          <p role="alert" className="text-xs text-red-600 dark:text-red-400 flex items-center gap-1">
            <AlertCircle className="w-3.5 h-3.5 shrink-0" />{error}
          </p>
        )}
        <div className="flex gap-2">
          <button
            type="button"
            onClick={() => {
              setEditing(false);
              setError('');
              setForm({
                name: loc.name,
                latitude: String(loc.latitude),
                longitude: String(loc.longitude),
                radius_meters: String(loc.radius_meters),
              });
            }}
            className="btn-secondary flex-1 sm:flex-none min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
          >
            {t('common.cancel')}
          </button>
          <button
            type="button"
            onClick={handleSave}
            disabled={!form.name.trim() || !form.latitude.trim() || !form.longitude.trim() || updateMut.isPending}
            className="btn-primary flex-1 sm:flex-none min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
          >
            {updateMut.isPending ? t('common.saving') : t('common.save')}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="py-2.5 px-1 space-y-1">
      <div className="flex items-center gap-3">
        <MapPin className={`w-4 h-4 shrink-0 ${loc.is_active ? 'text-sky-500' : 'text-[var(--subtle-foreground)]'}`} />
        <div className="flex-1 min-w-0">
          <div className="flex items-center gap-2">
            <p className="text-sm font-medium text-[var(--foreground)] truncate">{loc.name}</p>
            {!loc.is_active && (
              <span className="badge-neutral">
                {t('common.inactive')}
              </span>
            )}
          </div>
          <p className="text-xs text-[var(--muted-foreground)]">
            {t('attendance.geofence.coords', { lat: loc.latitude.toFixed(4), lng: loc.longitude.toFixed(4), radius: loc.radius_meters })}
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={loc.is_active}
          disabled={updateMut.isPending}
          onClick={() => updateMut.mutate({ is_active: !loc.is_active })}
          className={`min-h-11 sm:min-h-8 px-2.5 rounded-lg text-xs font-medium border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
            loc.is_active
              ? 'border-emerald-200 dark:border-emerald-500/30 bg-emerald-50 dark:bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
              : 'border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--muted-foreground)]'
          }`}
        >
          {loc.is_active ? t('common.active') : t('common.inactive')}
        </button>
        <button
          type="button"
          onClick={() => {
            setForm({
              name: loc.name,
              latitude: String(loc.latitude),
              longitude: String(loc.longitude),
              radius_meters: String(loc.radius_meters),
            });
            setError('');
            setEditing(true);
          }}
          className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 flex items-center justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] rounded-lg transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
          title={t('attendance.geofence.editLocation')}
          aria-label={t('attendance.geofence.editLocation')}
        >
          <Pencil className="w-4 h-4" />
        </button>
        <button
          type="button"
          onClick={async () => {
            const ok = await confirmDialog({
              description: t('attendance.geofence.removeConfirm', { name: loc.name }),
              variant: 'danger',
            });
            if (ok) {
              deleteMut.mutate();
            }
          }}
          disabled={deleteMut.isPending}
          className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 flex items-center justify-center text-[var(--muted-foreground)] hover:text-red-600 dark:hover:text-red-400 rounded-lg transition-colors disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
          title={t('attendance.geofence.remove')}
          aria-label={t('attendance.geofence.remove')}
        >
          <Trash2 className="w-4 h-4" />
        </button>
      </div>
      {error && (
        <p role="alert" className="text-xs text-red-600 dark:text-red-400 pl-7 flex items-center gap-1">
          <AlertCircle className="w-3.5 h-3.5 shrink-0" />{error}
        </p>
      )}
    </div>
  );
}

export function GeofenceCard() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const [showAdd, setShowAdd] = useState(false);
  const [modeError, setModeError] = useState('');

  const {
    data: locations = [],
    isLoading: locationsLoading,
    isError: locationsError,
    error: locationsErrObj,
    refetch: refetchLocations,
  } = useQuery({
    queryKey: ['geofence-locations'],
    queryFn: listLocations,
  });

  const { data: modeData, isError: modeLoadError, refetch: refetchMode } = useQuery({
    queryKey: ['geofence-mode'],
    queryFn: getGeofenceMode,
  });

  const modeMut = useMutation({
    mutationFn: (mode: string) => setGeofenceMode(mode),
    onSuccess: () => {
      setModeError('');
      void queryClient.invalidateQueries({ queryKey: ['geofence-mode'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-method'] });
    },
    onError: (e) => setModeError(getErrorMessage(e, t('attendance.geofence.modeFailed'))),
  });

  const currentMode = modeData?.mode ?? 'none';

  return (
    <div className="card !p-0 overflow-hidden">
      <div className="p-5 sm:p-6 border-b border-[var(--border)]">
        <div className="flex items-center gap-2 mb-1">
          <Shield className="w-5 h-5 text-[var(--accent-1)]" />
          <h2 className="font-semibold text-[var(--foreground)]">{t('attendance.geofence.title')}</h2>
        </div>
        <p className="text-sm text-[var(--muted-foreground)]">
          {t('attendance.geofence.body')}
        </p>
      </div>

      <div className="p-5 sm:p-6 space-y-5">
        <div>
          <p className="block text-sm font-medium text-[var(--foreground)] mb-2">{t('attendance.geofence.modeLabel')}</p>
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
            {MODE_VALUES.map(mode => (
              <button
                key={mode}
                type="button"
                aria-pressed={currentMode === mode}
                onClick={() => modeMut.mutate(mode)}
                className={`relative p-3 rounded-xl border-2 text-left transition-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                  currentMode === mode
                    ? 'border-[var(--accent-1)] bg-[var(--accent-soft)]'
                    : 'border-[var(--border)] hover:border-[var(--border-strong)]'
                }`}
              >
                <p className="text-sm font-semibold text-[var(--foreground)] pr-5">{modeLabel(mode, t)}</p>
                <p className="text-xs text-[var(--muted-foreground)] mt-0.5">{modeDesc(mode, t)}</p>
                {currentMode === mode && (
                  <CheckCircle2 className="w-3.5 h-3.5 text-[var(--accent-1)] absolute top-3 right-3 sm:static sm:mt-1.5" />
                )}
              </button>
            ))}
          </div>
          {modeError && (
            <p role="alert" className="mt-2 text-sm text-red-600 dark:text-red-400 flex items-center gap-1">
              <AlertCircle className="w-3.5 h-3.5 shrink-0" />{modeError}
            </p>
          )}
        </div>

        {/* Locations */}
        <div>
          <div className="flex items-center justify-between mb-2">
            <span className="text-sm font-medium text-[var(--foreground)]">{t('attendance.geofence.locationsLabel')}</span>
            <button
              type="button"
              onClick={() => setShowAdd(true)}
              className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
            >
              <Plus className="w-3.5 h-3.5" /> {t('common.add')}
            </button>
          </div>

          {showAdd && (
            <AddLocationForm existingLocations={locations} onClose={() => setShowAdd(false)} />
          )}

          {locationsLoading ? (
            <div className="space-y-2 py-2">
              <Skeleton className="h-12 w-full rounded-lg" />
              <Skeleton className="h-12 w-full rounded-lg" />
            </div>
          ) : locationsError || modeLoadError ? (
            <EmptyState
              compact
              icon={AlertCircle}
              title={getErrorMessage(locationsErrObj, t('attendance.geofence.loadFailed'))}
              action={
                <button
                  type="button"
                  onClick={() => { void refetchLocations(); void refetchMode(); }}
                  className="btn-secondary"
                >
                  <RefreshCw className="w-3 h-3" /> {t('common.retry')}
                </button>
              }
            />
          ) : locations.length === 0 && !showAdd ? (
            <p className="text-xs text-[var(--muted-foreground)] py-4 text-center">
              {t('attendance.geofence.empty')}{currentMode !== 'none' && ` ${t('attendance.geofence.emptyHint')}`}
            </p>
          ) : (
            <div className="divide-y divide-[var(--border)]">
              {locations.map(loc => (
                <LocationRow key={loc.id} loc={loc} existingLocations={locations} />
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
