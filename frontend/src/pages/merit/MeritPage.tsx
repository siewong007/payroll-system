import { useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { Award, Loader2 } from 'lucide-react';
import { PageHeader } from '@/components/ui/PageHeader';
import { FormField } from '@/components/ui/FormField';
import { EmptyState } from '@/components/ui/EmptyState';
import { useToast } from '@/lib/toast';
import { useConfirm } from '@/lib/confirm';
import { getErrorMessage } from '@/lib/utils';
import {
  applyMeritTemplate,
  createMeritItem,
  deleteMeritEntry,
  getMeritEntries,
  getMeritItems,
  getMeritSummary,
  recordMeritEntry,
  removeMeritItem,
  updateMeritItem,
  type MeritItem,
  type MeritScore,
} from '@/api/merit';

function currentMonth(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}`;
}

function localDate(month: string): string {
  const now = new Date();
  const todayMonth = currentMonth();
  if (todayMonth === month) {
    return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
  }
  return `${month}-01`;
}

const BAND_CLASS: Record<MeritScore['band'], string> = {
  excellent: 'bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-200',
  very_good: 'bg-green-100 text-green-800 dark:bg-green-950 dark:text-green-200',
  good: 'bg-sky-100 text-sky-800 dark:bg-sky-950 dark:text-sky-200',
  satisfactory: 'bg-amber-100 text-amber-900 dark:bg-amber-950 dark:text-amber-200',
  needs_improvement: 'bg-rose-100 text-rose-800 dark:bg-rose-950 dark:text-rose-200',
};

export function MeritPage() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const queryClient = useQueryClient();
  const [month, setMonth] = useState(currentMonth);
  const [department, setDepartment] = useState('');
  const [view, setView] = useState<'scores' | 'catalog'>('scores');
  const [showInactive, setShowInactive] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [itemId, setItemId] = useState('');
  const [occurredOn, setOccurredOn] = useState(() => localDate(currentMonth()));
  const [quantity, setQuantity] = useState('1');
  const [note, setNote] = useState('');
  const [newDepartment, setNewDepartment] = useState('Housekeeping');
  const [newName, setNewName] = useState('');
  const [newPolarity, setNewPolarity] = useState<'merit' | 'demerit'>('merit');
  const [newMode, setNewMode] = useState<'fixed' | 'per_minute'>('fixed');
  const [newPoints, setNewPoints] = useState('2');

  const itemsQuery = useQuery({
    queryKey: ['merit-items'],
    queryFn: () => getMeritItems(false),
  });
  const summaryQuery = useQuery({
    queryKey: ['merit-summary', month, department],
    queryFn: () => getMeritSummary(month, department),
  });
  const entriesQuery = useQuery({
    queryKey: ['merit-entries', month, selectedId],
    queryFn: () => getMeritEntries(month, selectedId!),
    enabled: !!selectedId,
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['merit-items'] });
    await queryClient.invalidateQueries({ queryKey: ['merit-summary'] });
    await queryClient.invalidateQueries({ queryKey: ['merit-entries'] });
  };

  const loadSheet = useMutation({
    mutationFn: applyMeritTemplate,
    onSuccess: async () => {
      toast.success(t('merit.sheetLoaded'));
      await invalidate();
    },
    onError: (err) => toast.error(getErrorMessage(err, t('merit.sheetFailed'))),
  });

  const record = useMutation({
    mutationFn: recordMeritEntry,
    onSuccess: async () => {
      toast.success(t('merit.recorded'));
      setNote('');
      await invalidate();
    },
    onError: (err) => toast.error(getErrorMessage(err, t('merit.recordFailed'))),
  });

  const removeEntry = useMutation({
    mutationFn: deleteMeritEntry,
    onSuccess: async () => {
      toast.success(t('merit.removed'));
      await invalidate();
    },
    onError: (err) => toast.error(getErrorMessage(err, t('merit.removeFailed'))),
  });

  const saveItem = useMutation({
    mutationFn: createMeritItem,
    onSuccess: async () => {
      toast.success(t('merit.itemSaved'));
      setNewName('');
      await invalidate();
    },
    onError: (err) => toast.error(getErrorMessage(err, t('merit.itemFailed'))),
  });

  const changeItem = useMutation({
    mutationFn: ({ id, body }: { id: string; body: MeritItemInputActive }) => updateMeritItem(id, body),
    onSuccess: async () => {
      toast.success(t('merit.itemSaved'));
      await invalidate();
    },
    onError: (err) => toast.error(getErrorMessage(err, t('merit.itemFailed'))),
  });

  const dropItem = useMutation({
    mutationFn: removeMeritItem,
    onSuccess: async (result) => {
      toast.success(result.deactivated ? t('merit.deactivated') : t('merit.itemRemoved'));
      await invalidate();
    },
    onError: (err) => toast.error(getErrorMessage(err, t('merit.itemFailed'))),
  });

  const items = useMemo(() => itemsQuery.data ?? [], [itemsQuery.data]);
  const departments = useMemo(
    () => [...new Set(items.map((item) => item.department))].sort(),
    [items],
  );
  const activeItems = items.filter((item) => item.is_active && (!department || item.department === department));
  const selectedItem = activeItems.find((item) => item.id === itemId) ?? items.find((item) => item.id === itemId);
  const selectedRow = summaryQuery.data?.rows.find((row) => row.employee_id === selectedId);

  const onMonth = (value: string) => {
    setMonth(value);
    setOccurredOn(localDate(value));
  };

  const submitMark = () => {
    if (!selectedId || !itemId) return;
    const parsed = Number(quantity);
    record.mutate({
      employee_id: selectedId,
      item_id: itemId,
      occurred_on: occurredOn,
      quantity: Number.isFinite(parsed) ? parsed : undefined,
      note: note.trim() || undefined,
    });
  };

  const submitItem = () => {
    const magnitude = Math.abs(Number(newPoints));
    if (!newName.trim() || !Number.isFinite(magnitude) || magnitude < 1) return;
    const polarity = newMode === 'per_minute' ? 'demerit' : newPolarity;
    saveItem.mutate({
      department: newDepartment.trim(),
      polarity,
      name: newName.trim(),
      score_mode: newMode,
      points: polarity === 'merit' ? magnitude : -magnitude,
    });
  };

  return (
    <div className="space-y-6">
      <PageHeader
        title={t('merit.title')}
        subtitle={t('merit.subtitle')}
        actions={
          <button
            type="button"
            className="btn-secondary w-full sm:w-auto"
            onClick={() => loadSheet.mutate()}
            disabled={loadSheet.isPending}
          >
            {loadSheet.isPending && <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />}
            {t('merit.loadSheet')}
          </button>
        }
      />
      <p className="text-sm text-[var(--muted-foreground)]">{t('merit.loadSheetHint')}</p>

      <div className="flex flex-wrap items-end gap-3">
        <FormField label={t('merit.month')}>
          {(aria) => (
            <input
              {...aria}
              type="month"
              className="form-input"
              value={month}
              onChange={(event) => onMonth(event.target.value)}
            />
          )}
        </FormField>
        <FormField label={t('merit.department')}>
          {(aria) => (
            <select
              {...aria}
              className="form-input"
              value={department}
              onChange={(event) => setDepartment(event.target.value)}
            >
              <option value="">{t('merit.allDepartments')}</option>
              {departments.map((name) => (
                <option key={name} value={name}>{name}</option>
              ))}
            </select>
          )}
        </FormField>
        <div className="flex gap-2">
          <button type="button" className={view === 'scores' ? 'btn-primary' : 'btn-secondary'} onClick={() => setView('scores')}>
            {t('merit.scores')}
          </button>
          <button type="button" className={view === 'catalog' ? 'btn-primary' : 'btn-secondary'} onClick={() => setView('catalog')}>
            {t('merit.catalog')}
          </button>
        </div>
      </div>

      {view === 'scores' ? (
        <div className="grid grid-cols-1 gap-6 xl:grid-cols-5">
          <div className="card !p-0 overflow-hidden xl:col-span-3">
            {summaryQuery.isError ? (
              <EmptyState
                icon={Award}
                title={t('merit.loadFailed')}
                description={getErrorMessage(summaryQuery.error, t('merit.loadFailed'))}
              />
            ) : summaryQuery.isLoading ? (
              <p className="p-5 text-sm text-[var(--muted-foreground)]">{t('common.loading')}</p>
            ) : (summaryQuery.data?.rows.length ?? 0) === 0 ? (
              <EmptyState icon={Award} title={t('merit.noScores')} />
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full text-left text-sm">
                  <thead className="text-xs uppercase text-[var(--muted-foreground)]">
                    <tr>
                      <th className="px-4 py-3 font-medium">{t('merit.employee')}</th>
                      <th className="px-4 py-3 font-medium">{t('merit.score')}</th>
                      <th className="px-4 py-3 font-medium">{t('merit.band')}</th>
                      <th className="px-4 py-3 font-medium">{t('merit.merits')}</th>
                      <th className="px-4 py-3 font-medium">{t('merit.demerits')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {summaryQuery.data?.rows.map((row) => (
                      <tr
                        key={row.employee_id}
                        className={`cursor-pointer border-t border-[var(--border)] ${selectedId === row.employee_id ? 'bg-black/[0.04] dark:bg-white/[0.06]' : ''}`}
                        onClick={() => setSelectedId(row.employee_id)}
                      >
                        <td className="px-4 py-3">
                          <div className="font-medium">{row.full_name}</div>
                          <div className="text-xs text-[var(--muted-foreground)]">
                            {row.employee_number}{row.department ? ` · ${row.department}` : ''}
                          </div>
                        </td>
                        <td className="px-4 py-3 tabular-nums">{row.score}</td>
                        <td className="px-4 py-3">
                          <span className={`rounded-full px-2 py-0.5 text-xs font-medium ${BAND_CLASS[row.band]}`}>
                            {t(`merit.bands.${row.band}`)}
                          </span>
                        </td>
                        <td className="px-4 py-3 tabular-nums">+{row.merit_points}</td>
                        <td className="px-4 py-3 tabular-nums">{row.demerit_points}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>

          <div className="card space-y-4 xl:col-span-2">
            <h2 className="text-sm font-semibold">
              {selectedRow ? selectedRow.full_name : t('merit.record')}
            </h2>
            {!selectedId ? (
              <p className="text-sm text-[var(--muted-foreground)]">{t('merit.chooseEmployee')}</p>
            ) : (
              <>
                <FormField label={t('merit.item')} required>
                  {(aria) => (
                    <select {...aria} className="form-input" value={itemId} onChange={(event) => setItemId(event.target.value)}>
                      <option value="">{t('merit.item')}</option>
                      {activeItems.map((item) => (
                        <option key={item.id} value={item.id}>
                          {item.department} · {item.name} ({item.points > 0 ? `+${item.points}` : item.points}{item.score_mode === 'per_minute' ? '/min' : ''})
                        </option>
                      ))}
                    </select>
                  )}
                </FormField>
                {selectedItem?.guidance && (
                  <p className="text-xs text-[var(--muted-foreground)]">{selectedItem.guidance}</p>
                )}
                <div className="grid grid-cols-2 gap-3">
                  <FormField label={t('merit.date')} required>
                    {(aria) => (
                      <input {...aria} type="date" className="form-input" value={occurredOn} onChange={(event) => setOccurredOn(event.target.value)} />
                    )}
                  </FormField>
                  <FormField label={selectedItem?.score_mode === 'per_minute' ? t('merit.minutes') : t('merit.quantity')} required>
                    {(aria) => (
                      <input {...aria} type="number" min={1} className="form-input" value={quantity} onChange={(event) => setQuantity(event.target.value)} />
                    )}
                  </FormField>
                </div>
                <FormField label={t('merit.note')}>
                  {(aria) => (
                    <input {...aria} className="form-input" value={note} maxLength={500} onChange={(event) => setNote(event.target.value)} />
                  )}
                </FormField>
                <button type="button" className="btn-primary" onClick={submitMark} disabled={record.isPending || !itemId}>
                  {t('merit.record')}
                </button>
                <h3 className="text-sm font-semibold">{t('merit.entries')}</h3>
                {entriesQuery.isLoading ? (
                  <p className="text-sm text-[var(--muted-foreground)]">{t('common.loading')}</p>
                ) : (entriesQuery.data?.length ?? 0) === 0 ? (
                  <p className="text-sm text-[var(--muted-foreground)]">{t('merit.noEntries')}</p>
                ) : (
                  <ul className="space-y-2">
                    {entriesQuery.data?.map((entry) => (
                      <li key={entry.id} className="flex items-start justify-between gap-3 border-t border-[var(--border)] pt-2 text-sm">
                        <div>
                          <div>{entry.item_name}</div>
                          <div className="text-xs text-[var(--muted-foreground)]">
                            {entry.occurred_on} · {entry.points_applied > 0 ? `+${entry.points_applied}` : entry.points_applied}
                            {entry.note ? ` · ${entry.note}` : ''}
                          </div>
                        </div>
                        <button
                          type="button"
                          className="btn-danger"
                          onClick={async () => {
                            const ok = await confirmDialog({ description: t('merit.removeEntry'), variant: 'danger' });
                            if (ok) removeEntry.mutate(entry.id);
                          }}
                        >
                          {t('common.delete')}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </>
            )}
          </div>
        </div>
      ) : (
        <div className="space-y-4">
          <div className="card grid grid-cols-1 gap-3 md:grid-cols-6">
            <FormField label={t('merit.department')} required>
              {(aria) => (
                <input {...aria} className="form-input md:col-span-1" value={newDepartment} onChange={(event) => setNewDepartment(event.target.value)} />
              )}
            </FormField>
            <div className="md:col-span-2">
              <FormField label={t('merit.itemName')} required>
                {(aria) => (
                  <input {...aria} className="form-input" value={newName} onChange={(event) => setNewName(event.target.value)} />
                )}
              </FormField>
            </div>
            <FormField label={t('merit.polarity')}>
              {(aria) => (
                <select {...aria} className="form-input" value={newPolarity} disabled={newMode === 'per_minute'} onChange={(event) => setNewPolarity(event.target.value as 'merit' | 'demerit')}>
                  <option value="merit">{t('merit.polarityMerit')}</option>
                  <option value="demerit">{t('merit.polarityDemerit')}</option>
                </select>
              )}
            </FormField>
            <FormField label={t('merit.scoreMode')}>
              {(aria) => (
                <select {...aria} className="form-input" value={newMode} onChange={(event) => setNewMode(event.target.value as 'fixed' | 'per_minute')}>
                  <option value="fixed">{t('merit.fixed')}</option>
                  <option value="per_minute">{t('merit.perMinute')}</option>
                </select>
              )}
            </FormField>
            <FormField label={newMode === 'per_minute' ? t('merit.perMinuteRate') : t('merit.points')} required>
              {(aria) => (
                <input {...aria} type="number" min={1} className="form-input" value={newPoints} onChange={(event) => setNewPoints(event.target.value)} />
              )}
            </FormField>
            <div className="md:col-span-6">
              <button type="button" className="btn-primary" onClick={submitItem} disabled={saveItem.isPending}>
                {t('merit.addItem')}
              </button>
            </div>
          </div>
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={showInactive} onChange={(event) => setShowInactive(event.target.checked)} />
            {t('merit.showInactive')}
          </label>
          {items.filter((item) => (showInactive || item.is_active) && (!department || item.department === department)).length === 0 ? (
            <EmptyState icon={Award} title={t('merit.emptyCatalog')} />
          ) : (
            <CatalogList
              items={items.filter((item) => (showInactive || item.is_active) && (!department || item.department === department))}
              onRate={(item, points) => changeItem.mutate({
                id: item.id,
                body: { ...itemFields(item), points, is_active: item.is_active },
              })}
              onToggle={async (item) => {
                if (item.is_active) {
                  const ok = await confirmDialog({ description: t('merit.removeItem'), variant: 'danger' });
                  if (ok) dropItem.mutate(item.id);
                  return;
                }
                changeItem.mutate({
                  id: item.id,
                  body: { ...itemFields(item), is_active: true },
                });
              }}
            />
          )}
        </div>
      )}
    </div>
  );
}

type MeritItemInputActive = MeritItemInput & { is_active: boolean };

function itemFields(item: MeritItem) {
  return {
    department: item.department,
    polarity: item.polarity,
    name: item.name,
    score_mode: item.score_mode,
    points: item.points,
    guidance: item.guidance,
  };
}

function CatalogList({
  items,
  onRate,
  onToggle,
}: {
  items: MeritItem[];
  onRate: (item: MeritItem, points: number) => void;
  onToggle: (item: MeritItem) => void;
}) {
  const { t } = useTranslation();
  const [rates, setRates] = useState<Record<string, string>>({});
  return (
    <ul className="card !p-0 divide-y divide-[var(--border)] overflow-hidden">
      {items.map((item) => (
        <li key={item.id} className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-sm">
          <div>
            <div className="font-medium">{item.name}</div>
            <div className="text-xs text-[var(--muted-foreground)]">
              {item.department} · {item.polarity === 'merit' ? t('merit.polarityMerit') : t('merit.polarityDemerit')}
              {item.guidance ? ` · ${item.guidance}` : ''}
              {!item.is_active ? ` · ${t('merit.inactive')}` : ''}
            </div>
          </div>
          <div className="flex items-center gap-2">
            {item.score_mode === 'per_minute' ? (
              <>
                <label className="text-xs text-[var(--muted-foreground)]" htmlFor={`rate-${item.id}`}>{t('merit.perMinuteRate')}</label>
                <input
                  id={`rate-${item.id}`}
                  type="number"
                  className="form-input w-24"
                  value={rates[item.id] ?? String(item.points)}
                  onChange={(event) => setRates((current) => ({ ...current, [item.id]: event.target.value }))}
                />
                <button
                  type="button"
                  className="btn-secondary"
                  onClick={() => {
                    const raw = Number(rates[item.id] ?? item.points);
                    if (!Number.isFinite(raw) || raw === 0) return;
                    onRate(item, raw > 0 ? -raw : raw);
                  }}
                >
                  {t('common.save')}
                </button>
              </>
            ) : (
              <span className="tabular-nums">{item.points > 0 ? `+${item.points}` : item.points}</span>
            )}
            <button type="button" className={item.is_active ? 'btn-danger' : 'btn-secondary'} onClick={() => onToggle(item)}>
              {item.is_active ? t('merit.deactivate') : t('merit.restore')}
            </button>
          </div>
        </li>
      ))}
    </ul>
  );
}

type MeritItemInput = {
  department: string;
  polarity: 'merit' | 'demerit';
  name: string;
  score_mode: 'fixed' | 'per_minute';
  points: number;
  guidance?: string | null;
};
