import { useEffect, useId, useMemo, useState, type ReactNode } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { ArrowLeft, Award, Clock, Download, Loader2, Pencil, Search, X } from 'lucide-react';
import { PageHeader } from '@/components/ui/PageHeader';
import { HelpArticleLink } from '@/pages/help/HelpArticleLink';
import { FormField } from '@/components/ui/FormField';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import { useCodeItems } from '@/hooks/useCodeItems';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { usePermissions } from '@/hooks/usePermissions';
import { useToast } from '@/lib/toast';
import { useConfirm } from '@/lib/confirm';
import { getErrorMessage } from '@/lib/utils';
import {
  applyMeritTemplate,
  createMeritItem,
  deleteMeritEntry,
  exportMeritCsv,
  getMeritEntries,
  getMeritItems,
  getMeritSummary,
  recordMeritEntry,
  removeMeritItem,
  updateMeritItem,
  type MeritItem,
  type MeritScore,
} from '@/api/merit';
import { MeritLateAssistModal } from './MeritLateAssistModal';
import {
  appliedPoints,
  dateInMonth,
  formatSigned,
  monthDateRange,
  quantityLimit,
} from './meritForm';
import { sheetItemGuidance, sheetItemName } from './sheetCopy';

const VISIBLE_ITEMS = 6;

function currentMonth(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}`;
}

function localDate(month: string): string {
  const now = new Date();
  const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
  return dateInMonth(today, month) ? today : `${month}-01`;
}

type ItemDraft = {
  department: string;
  polarity: 'merit' | 'demerit';
  name: string;
  score_mode: 'fixed' | 'per_minute';
  points: number;
  guidance?: string | null;
  is_active: boolean;
};

function itemDraft(item: MeritItem, points = item.points, isActive = item.is_active): ItemDraft {
  return {
    department: item.department,
    polarity: item.polarity,
    name: item.name,
    score_mode: item.score_mode,
    points,
    guidance: item.guidance,
    is_active: isActive,
  };
}

export function MeritPage() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const queryClient = useQueryClient();
  const departmentListId = useId();
  const editFormId = useId();
  const { getGroup } = useCodeItems(['DEPARTMENT']);
  const { can } = usePermissions();
  const canManageMerit = can('manage_merit');
  const isLargeScreen = useMediaQuery('(min-width: 1024px)', true);
  const [month, setMonth] = useState(currentMonth);
  const [department, setDepartment] = useState('');
  const [employeeSearch, setEmployeeSearch] = useState('');
  const [view, setView] = useState<'scores' | 'catalog'>('scores');
  const [showInactive, setShowInactive] = useState(false);
  const [showAllMatches, setShowAllMatches] = useState(false);
  const [catalogQuery, setCatalogQuery] = useState('');
  const [adding, setAdding] = useState(false);
  const [editingItem, setEditingItem] = useState<MeritItem | null>(null);
  const [editName, setEditName] = useState('');
  const [editDepartment, setEditDepartment] = useState('');
  const [editGuidance, setEditGuidance] = useState('');
  const [editPoints, setEditPoints] = useState('');
  const [editError, setEditError] = useState('');
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [itemId, setItemId] = useState('');
  const [occurredOn, setOccurredOn] = useState(() => localDate(currentMonth()));
  const [quantity, setQuantity] = useState('1');
  const [note, setNote] = useState('');
  const [query, setQuery] = useState('');
  const [sheet, setSheet] = useState('');
  const [polarity, setPolarity] = useState<'' | 'merit' | 'demerit'>('');
  const [dateError, setDateError] = useState('');
  const [newDepartment, setNewDepartment] = useState('Housekeeping');
  const [newName, setNewName] = useState('');
  const [newPolarity, setNewPolarity] = useState<'merit' | 'demerit'>('merit');
  const [newMode, setNewMode] = useState<'fixed' | 'per_minute'>('fixed');
  const [newPoints, setNewPoints] = useState('2');
  const [newGuidance, setNewGuidance] = useState('');
  const [nameError, setNameError] = useState('');
  const [pointsError, setPointsError] = useState('');
  const [lateAssistOpen, setLateAssistOpen] = useState(false);
  const [exportingCsv, setExportingCsv] = useState(false);

  const itemsQuery = useQuery({ queryKey: ['merit-items'], queryFn: () => getMeritItems(false) });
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
      setQuantity('1');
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
      setNameError('');
      setPointsError('');
      setAdding(false);
      await invalidate();
    },
    onError: (err) => toast.error(getErrorMessage(err, t('merit.itemFailed'))),
  });

  const changeItem = useMutation({
    mutationFn: ({ id, body }: { id: string; body: ItemDraft }) => updateMeritItem(id, body),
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
  const allRows = useMemo(() => summaryQuery.data?.rows ?? [], [summaryQuery.data]);
  const rows = useMemo(() => {
    const q = employeeSearch.trim().toLowerCase();
    if (!q) return allRows;
    return allRows.filter(
      (r) =>
        r.full_name.toLowerCase().includes(q) ||
        r.employee_number.toLowerCase().includes(q),
    );
  }, [allRows, employeeSearch]);
  const activeItems = useMemo(() => items.filter((item) => item.is_active), [items]);
  const sheetNames = useMemo(
    () => [...new Set(activeItems.map((item) => item.department))].sort(),
    [activeItems],
  );
  const departmentOptions = useMemo(() => {
    const names = new Set<string>(sheetNames);
    for (const row of allRows) {
      if (row.department) names.add(row.department);
    }
    return [...names].sort();
  }, [sheetNames, allRows]);
  const selectedRow = rows.find((row) => row.employee_id === selectedId) ?? null;
  const selectedItem = activeItems.find((item) => item.id === itemId) ?? null;
  const range = monthDateRange(month);
  const mark = selectedItem
    ? appliedPoints(selectedItem.points, quantity, selectedItem.score_mode)
    : null;
  const quantityError =
    selectedItem && !mark
      ? t('merit.quantityInvalid', { max: quantityLimit(selectedItem.score_mode) })
      : '';

  const itemLabel = (item: MeritItem) => sheetItemName(t, item.template_key, item.name);
  const matches = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return activeItems
      .filter((item) => !sheet || item.department === sheet)
      .filter((item) => !polarity || item.polarity === polarity)
      .filter((item) => {
        if (!needle) return true;
        const label = sheetItemName(t, item.template_key, item.name).toLowerCase();
        return label.includes(needle) || item.name.toLowerCase().includes(needle);
      })
      .sort(
        (a, b) =>
          a.sort_order - b.sort_order ||
          sheetItemName(t, a.template_key, a.name).localeCompare(
            sheetItemName(t, b.template_key, b.name),
          ),
      );
  }, [activeItems, sheet, polarity, query, t]);

  useEffect(() => {
    if (!selectedId || !summaryQuery.isSuccess) return;
    if (!rows.some((row) => row.employee_id === selectedId)) {
      setSelectedId(null);
      setItemId('');
    }
  }, [rows, selectedId, summaryQuery.isSuccess]);

  const chooseEmployee = (row: MeritScore) => {
    setSelectedId(row.employee_id);
    setItemId('');
    setQuery('');
    setPolarity('');
    setQuantity('1');
    setNote('');
    setDateError('');
    const known = new Set(activeItems.map((item) => item.department));
    setSheet(row.department && known.has(row.department) ? row.department : '');
  };

  const onMonth = (value: string) => {
    setMonth(value);
    setOccurredOn(localDate(value));
    setDateError('');
  };

  const askLoad = async () => {
    if (items.length > 0) {
      const ok = await confirmDialog({ description: t('merit.reloadSheet'), variant: 'warning' });
      if (!ok) return;
    }
    loadSheet.mutate();
  };

  const submitMark = () => {
    if (!selectedId || !selectedItem || !mark) return;
    if (!dateInMonth(occurredOn, month)) {
      setDateError(t('merit.dateOutside'));
      return;
    }
    setDateError('');
    record.mutate({
      employee_id: selectedId,
      item_id: selectedItem.id,
      occurred_on: occurredOn,
      quantity: mark.quantity,
      note: note.trim() || undefined,
    });
  };

  const submitItem = () => {
    const magnitude = Number(newPoints);
    const max = newMode === 'per_minute' ? 60 : 50;
    const kind = newMode === 'per_minute' ? 'demerit' : newPolarity;
    const missing = !newName.trim() || !newDepartment.trim();
    const badPoints = !Number.isInteger(magnitude) || magnitude < 1 || magnitude > max;
    setNameError(missing ? t('merit.itemRequired') : '');
    setPointsError(badPoints ? t('merit.pointsInvalid') : '');
    if (missing || badPoints) return;
    saveItem.mutate({
      department: newDepartment.trim(),
      polarity: kind,
      name: newName.trim(),
      score_mode: newMode,
      points: kind === 'merit' ? magnitude : -magnitude,
      ...(newGuidance.trim() ? { guidance: newGuidance.trim() } : {}),
    });
    setNewGuidance('');
  };

  const catalogNeedle = catalogQuery.trim().toLowerCase();
  const visibleCatalog = items.filter(
    (item) =>
      (showInactive || item.is_active) &&
      (!department || item.department === department) &&
      (!catalogNeedle ||
        itemLabel(item).toLowerCase().includes(catalogNeedle) ||
        item.department.toLowerCase().includes(catalogNeedle)),
  );

  return (
    <div className="space-y-5">
      <PageHeader
        title={t('merit.title')}
        subtitle={t('merit.subtitle')}
        actions={
          <>
            {view === 'scores' && (
              <>
                {canManageMerit && (
                  <button
                    type="button"
                    onClick={() => setLateAssistOpen(true)}
                    className="btn-secondary w-full sm:w-auto"
                  >
                    <Clock className="w-4 h-4" aria-hidden="true" />
                    {t('merit.lateAssistButton')}
                  </button>
                )}
                <button
                  type="button"
                  disabled={exportingCsv}
                  onClick={async () => {
                    setExportingCsv(true);
                    try {
                      await exportMeritCsv(month, department || undefined);
                    } catch (err) {
                      toast.error(getErrorMessage(err, t('merit.exportFailed')));
                    } finally {
                      setExportingCsv(false);
                    }
                  }}
                  className="btn-secondary w-full sm:w-auto disabled:opacity-50"
                >
                  {exportingCsv ? (
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <Download className="w-4 h-4" aria-hidden="true" />
                  )}
                  {t('merit.exportCsv')}
                </button>
              </>
            )}
            <HelpArticleLink slug="merit-late-assist" compact />
          </>
        }
      />

      <div
        role="tablist"
        aria-label={t('merit.title')}
        className="tab-group w-full sm:w-auto"
      >
        {(['scores', 'catalog'] as const).map((key) => (
          <button
            key={key}
            type="button"
            role="tab"
            aria-selected={view === key}
            className={`tab-item ${view === key ? 'tab-item-active' : ''}`}
            onClick={() => setView(key)}
          >
            {t(key === 'scores' ? 'merit.scores' : 'merit.catalog')}
          </button>
        ))}
      </div>

      {view === 'scores' && (
        <div className="filter-bar grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
          <FormField label={t('merit.month')}>
            {(aria) => (
              <input
                {...aria}
                type="month"
                className="form-input min-w-0 max-w-full tabular-nums"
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
                {departmentOptions.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </select>
            )}
          </FormField>
          <FormField label={t('common.search')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={employeeSearch}
                onChange={(e) => setEmployeeSearch(e.target.value)}
                placeholder={t('employees.searchPlaceholder')}
                className="form-input"
              />
            )}
          </FormField>
        </div>
      )}

      {view === 'scores' ? (
        <ScoresView
          isLargeScreen={isLargeScreen}
          loading={summaryQuery.isLoading || itemsQuery.isLoading}
          error={
            summaryQuery.isError ? getErrorMessage(summaryQuery.error, t('merit.loadFailed')) : ''
          }
          rows={rows}
          selectedId={selectedId}
          onSelect={chooseEmployee}
          onBack={() => setSelectedId(null)}
          panel={
            activeItems.length === 0 && !itemsQuery.isLoading ? (
              <EmptyState
                icon={Award}
                title={t('merit.emptyCatalog')}
                description={canManageMerit ? t('merit.loadSheetHint') : undefined}
                action={
                  canManageMerit ? (
                    <LoadButton
                      pending={loadSheet.isPending}
                      onClick={askLoad}
                      label={t('merit.loadSheet')}
                    />
                  ) : undefined
                }
              />
            ) : !selectedRow ? (
              <p className="text-sm text-[var(--muted-foreground)]">{t('merit.chooseEmployee')}</p>
            ) : (
              <div className="space-y-4">
                <div className="flex items-baseline justify-between gap-3">
                  <h2 className="text-sm font-medium">{selectedRow.full_name}</h2>
                  <p className="text-sm tabular-nums">
                    <span className="font-medium">{selectedRow.score}</span>
                    <span className="ml-2 text-[var(--muted-foreground)]">
                      {t(`merit.bands.${selectedRow.band}`)}
                    </span>
                  </p>
                </div>
                {!canManageMerit ? null : selectedItem ? (
                  <div className="space-y-3">
                    <div className="flex items-start justify-between gap-3">
                      <div>
                        <p className="text-sm">{itemLabel(selectedItem)}</p>
                        {sheetItemGuidance(t, selectedItem.guidance) && (
                          <p className="mt-1 text-xs text-[var(--muted-foreground)]">
                            {sheetItemGuidance(t, selectedItem.guidance)}
                          </p>
                        )}
                      </div>
                      <button
                        type="button"
                        className="btn-ghost shrink-0"
                        onClick={() => setItemId('')}
                      >
                        {t('merit.changeItem')}
                      </button>
                    </div>
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                      <FormField label={t('merit.date')} required error={dateError || undefined}>
                        {(aria) => (
                          <input
                            {...aria}
                            type="date"
                            className="form-input min-w-0 max-w-full tabular-nums"
                            min={range?.min}
                            max={range?.max}
                            value={occurredOn}
                            onChange={(event) => {
                              setOccurredOn(event.target.value);
                              setDateError('');
                            }}
                          />
                        )}
                      </FormField>
                      <FormField
                        label={
                          selectedItem.score_mode === 'per_minute'
                            ? t('merit.minutes')
                            : t('merit.quantity')
                        }
                        required
                        error={quantityError || undefined}
                      >
                        {(aria) => (
                          <div className="space-y-1.5">
                            <input
                              {...aria}
                              inputMode="numeric"
                              className="form-input tabular-nums"
                              value={quantity}
                              onChange={(event) => setQuantity(event.target.value)}
                            />
                            <div className="flex flex-wrap gap-1.5">
                              {(selectedItem.score_mode === 'per_minute' ? [5, 10, 15, 30] : [1, 2, 3, 5]).map((preset) => (
                                <button
                                  key={preset}
                                  type="button"
                                  onClick={() => setQuantity(String(preset))}
                                  aria-pressed={quantity === String(preset)}
                                  className={`min-h-11 min-w-11 sm:min-h-7 sm:min-w-8 px-2 rounded-lg border text-xs font-medium tabular-nums ${
                                    quantity === String(preset)
                                      ? 'border-[var(--accent-1)] bg-[var(--accent-soft)] text-[var(--accent-1)]'
                                      : 'border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--muted-foreground)] hover:text-[var(--foreground)]'
                                  }`}
                                >
                                  {preset}
                                </button>
                              ))}
                            </div>
                          </div>
                        )}
                      </FormField>
                    </div>
                    <FormField label={t('merit.note')}>
                      {(aria) => (
                        <input
                          {...aria}
                          className="form-input"
                          value={note}
                          maxLength={500}
                          onChange={(event) => setNote(event.target.value)}
                        />
                      )}
                    </FormField>
                    {mark && (
                      <p className="text-sm text-[var(--muted-foreground)]">
                        {t('merit.preview', { points: formatSigned(mark.total) })}
                      </p>
                    )}
                    <button
                      type="button"
                      className="btn-primary"
                      onClick={submitMark}
                      disabled={record.isPending || !mark}
                    >
                      {record.isPending && (
                        <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />
                      )}
                      {t('merit.record')}
                      {mark ? ` · ${formatSigned(mark.total)}` : ''}
                    </button>
                  </div>
                ) : (
                  <div className="space-y-3">
                    <FormField label={t('merit.searchItems')}>
                      {(aria) => (
                        <input
                          {...aria}
                          className="form-input"
                          value={query}
                          onChange={(event) => {
                            setQuery(event.target.value);
                            setShowAllMatches(false);
                          }}
                        />
                      )}
                    </FormField>
                    <div className="flex flex-wrap gap-1.5">
                      {sheetNames.length > 1 &&
                        sheetNames.map((name) => (
                          <FilterChip
                            key={name}
                            pressed={sheet === name}
                            onClick={() => {
                              setSheet(sheet === name ? '' : name);
                              setShowAllMatches(false);
                            }}
                          >
                            {name}
                          </FilterChip>
                        ))}
                      <FilterChip
                        pressed={polarity === 'merit'}
                        onClick={() => {
                          setPolarity(polarity === 'merit' ? '' : 'merit');
                          setShowAllMatches(false);
                        }}
                      >
                        {t('merit.polarityMerit')}
                      </FilterChip>
                      <FilterChip
                        pressed={polarity === 'demerit'}
                        onClick={() => {
                          setPolarity(polarity === 'demerit' ? '' : 'demerit');
                          setShowAllMatches(false);
                        }}
                      >
                        {t('merit.polarityDemerit')}
                      </FilterChip>
                    </div>
                    {matches.length === 0 ? (
                      <p className="text-sm text-[var(--muted-foreground)]">
                        {t('merit.noItemMatches')}
                      </p>
                    ) : (
                      <ul className="surface-panel divide-y divide-[var(--border)] overflow-hidden">
                        {matches.slice(0, showAllMatches ? undefined : VISIBLE_ITEMS).map((item) => (
                          <li key={item.id}>
                            <button
                              type="button"
                              className="flex min-h-11 w-full items-center justify-between gap-3 px-3 py-2 text-left text-sm hover:bg-[var(--surface-subtle)] transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--ring)]"
                              onClick={() => setItemId(item.id)}
                            >
                              <span>{itemLabel(item)}</span>
                              <span className="shrink-0 tabular-nums text-[var(--muted-foreground)]">
                                {formatSigned(item.points)}
                                {item.score_mode === 'per_minute' ? '/min' : ''}
                              </span>
                            </button>
                          </li>
                        ))}
                      </ul>
                    )}
                    {!showAllMatches && matches.length > VISIBLE_ITEMS && (
                      <button
                        type="button"
                        onClick={() => setShowAllMatches(true)}
                        className="btn-ghost min-h-11 sm:min-h-8 text-xs text-[var(--accent-1)]"
                      >
                        {t('merit.moreMatches', { count: matches.length - VISIBLE_ITEMS })}
                      </button>
                    )}
                  </div>
                )}
                <EntryList
                  loading={entriesQuery.isLoading}
                  entries={entriesQuery.data ?? []}
                  itemLabel={(entry) =>
                    sheetItemName(
                      t,
                      items.find((item) => item.id === entry.item_id)?.template_key,
                      entry.item_name,
                    )
                  }
                  onRemove={
                    canManageMerit
                      ? async (id) => {
                          const ok = await confirmDialog({
                            description: t('merit.removeEntry'),
                            variant: 'danger',
                          });
                          if (ok) removeEntry.mutate(id);
                        }
                      : undefined
                  }
                />
              </div>
            )
          }
        />
      ) : (
        <div className="space-y-4">
          {canManageMerit && (
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                className="btn-secondary"
                onClick={() => setAdding((open) => !open)}
              >
                {t('merit.addItem')}
              </button>
              <LoadButton
                pending={loadSheet.isPending}
                onClick={askLoad}
                label={t('merit.loadSheet')}
              />
            </div>
          )}
          {canManageMerit && adding && (
            <div className="card space-y-3">
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <FormField label={t('merit.department')} required>
                  {(aria) => (
                    <>
                      <input
                        {...aria}
                        list={departmentListId}
                        className="form-input"
                        value={newDepartment}
                        onChange={(event) => setNewDepartment(event.target.value)}
                      />
                      <datalist id={departmentListId}>
                        {getGroup('DEPARTMENT').map((item) => (
                          <option key={item.id} value={item.label} />
                        ))}
                      </datalist>
                    </>
                  )}
                </FormField>
                <FormField label={t('merit.itemName')} required error={nameError || undefined}>
                  {(aria) => (
                    <input
                      {...aria}
                      className="form-input"
                      value={newName}
                      onChange={(event) => {
                        setNewName(event.target.value);
                        setNameError('');
                      }}
                    />
                  )}
                </FormField>
                <FormField label={t('merit.polarity')}>
                  {(aria) => (
                    <select
                      {...aria}
                      className="form-input"
                      value={newPolarity}
                      disabled={newMode === 'per_minute'}
                      onChange={(event) =>
                        setNewPolarity(event.target.value as 'merit' | 'demerit')
                      }
                    >
                      <option value="merit">{t('merit.polarityMerit')}</option>
                      <option value="demerit">{t('merit.polarityDemerit')}</option>
                    </select>
                  )}
                </FormField>
                <FormField label={t('merit.scoreMode')}>
                  {(aria) => (
                    <select
                      {...aria}
                      className="form-input"
                      value={newMode}
                      onChange={(event) => setNewMode(event.target.value as 'fixed' | 'per_minute')}
                    >
                      <option value="fixed">{t('merit.fixed')}</option>
                      <option value="per_minute">{t('merit.perMinute')}</option>
                    </select>
                  )}
                </FormField>
                <FormField
                  label={newMode === 'per_minute' ? t('merit.perMinuteRate') : t('merit.points')}
                  required
                  error={pointsError || undefined}
                >
                  {(aria) => (
                    <input
                      {...aria}
                      inputMode="numeric"
                      className="form-input"
                      value={newPoints}
                      onChange={(event) => {
                        setNewPoints(event.target.value);
                        setPointsError('');
                      }}
                    />
                  )}
                </FormField>
              </div>
              <FormField label={t('merit.guidance')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    maxLength={300}
                    className="form-input"
                    value={newGuidance}
                    onChange={(event) => setNewGuidance(event.target.value)}
                  />
                )}
              </FormField>
              <div className="flex justify-end">
                <button
                  type="button"
                  className="btn-primary"
                  onClick={submitItem}
                  disabled={saveItem.isPending}
                >
                  {saveItem.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
                  {t('common.save')}
                </button>
              </div>
            </div>
          )}
          <div className="filter-bar flex flex-wrap items-center justify-between gap-3">
            <div className="relative flex-1 min-w-[200px] sm:max-w-xs">
              <Search className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 h-4 w-4 text-[var(--muted-foreground)]" aria-hidden="true" />
              <input
                type="text"
                value={catalogQuery}
                onChange={(event) => setCatalogQuery(event.target.value)}
                aria-label={t('merit.searchItems')}
                placeholder={t('merit.searchItems')}
                className="form-input pl-9 pr-11"
              />
              {catalogQuery && (
                <button
                  type="button"
                  onClick={() => setCatalogQuery('')}
                  aria-label={t('common.clear')}
                  className="absolute right-0.5 top-1/2 -translate-y-1/2 min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center rounded-md text-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  <X className="h-4 w-4" aria-hidden="true" />
                </button>
              )}
            </div>
            <select
              className="form-input sm:!w-auto"
              aria-label={t('merit.department')}
              value={department}
              onChange={(event) => setDepartment(event.target.value)}
            >
              <option value="">{t('merit.allDepartments')}</option>
              {departmentOptions.map((name) => (
                <option key={name} value={name}>
                  {name}
                </option>
              ))}
            </select>
            <label className="min-h-11 sm:min-h-9 inline-flex items-center gap-2 text-sm cursor-pointer">
              <input
                type="checkbox"
                checked={showInactive}
                onChange={(event) => setShowInactive(event.target.checked)}
                className="h-4 w-4 rounded accent-[var(--accent-1)]"
              />
              {t('merit.showInactive')}
            </label>
          </div>
          {visibleCatalog.length === 0 ? (
            <div className="card">
              <EmptyState
                icon={Award}
                title={t('merit.emptyCatalog')}
                description={items.length === 0 ? t('merit.loadSheetHint') : undefined}
              />
            </div>
          ) : (
            <CatalogList
              items={visibleCatalog}
              canManage={canManageMerit}
              onRate={(item, points) =>
                changeItem.mutate({ id: item.id, body: itemDraft(item, points) })
              }
              onEdit={(item) => {
                setEditingItem(item);
                setEditName(item.name);
                setEditDepartment(item.department);
                setEditGuidance(item.guidance ?? '');
                setEditPoints(String(Math.abs(item.points)));
                setEditError('');
              }}
              onToggle={async (item) => {
                if (item.is_active) {
                  const ok = await confirmDialog({
                    description: t('merit.removeItem'),
                    variant: 'danger',
                  });
                  if (ok) dropItem.mutate(item.id);
                  return;
                }
                changeItem.mutate({ id: item.id, body: itemDraft(item, item.points, true) });
              }}
            />
          )}
          {editingItem && (
            <Modal
              open
              onClose={() => {
                if (!changeItem.isPending) {
                  setEditingItem(null);
                  setEditError('');
                }
              }}
              title={t('common.edit')}
              maxWidth="max-w-md"
              footer={
                <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
                  <button
                    type="button"
                    disabled={changeItem.isPending}
                    onClick={() => {
                      setEditingItem(null);
                      setEditError('');
                    }}
                    className="btn-secondary w-full sm:w-auto disabled:opacity-50"
                  >
                    {t('common.cancel')}
                  </button>
                  <button
                    type="submit"
                    form={editFormId}
                    disabled={changeItem.isPending}
                    className="btn-primary w-full sm:w-auto disabled:opacity-50"
                  >
                    {changeItem.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
                    {t('common.save')}
                  </button>
                </div>
              }
            >
              <form
                id={editFormId}
                onSubmit={(e) => {
                  e.preventDefault();
                  const mag = Number(editPoints);
                  const max = editingItem.score_mode === 'per_minute' ? 60 : 50;
                  if (!editName.trim() || !editDepartment.trim()) {
                    setEditError(t('merit.itemRequired'));
                    return;
                  }
                  if (!Number.isInteger(mag) || mag < 1 || mag > max) {
                    setEditError(t('merit.pointsInvalid'));
                    return;
                  }
                  setEditError('');
                  changeItem.mutate(
                    {
                      id: editingItem.id,
                      body: {
                        ...itemDraft(
                          editingItem,
                          editingItem.polarity === 'merit' ? mag : -mag,
                        ),
                        name: editName.trim(),
                        department: editDepartment.trim(),
                        guidance: editGuidance.trim() || null,
                      },
                    },
                    {
                      onSuccess: () => {
                        setEditingItem(null);
                        setEditError('');
                      },
                    },
                  );
                }}
                className="space-y-3"
              >
                {editError && (
                  <div
                    role="alert"
                    className="rounded-lg border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-3 py-2 text-xs text-red-700 dark:text-red-300"
                  >
                    {editError}
                  </div>
                )}
                <FormField label={t('merit.department')} required>
                  {(aria) => (
                    <input
                      {...aria}
                      className="form-input"
                      value={editDepartment}
                      onChange={(e) => {
                        setEditDepartment(e.target.value);
                        setEditError('');
                      }}
                      required
                    />
                  )}
                </FormField>
                <FormField label={t('merit.itemName')} required>
                  {(aria) => (
                    <input
                      {...aria}
                      className="form-input"
                      value={editName}
                      onChange={(e) => {
                        setEditName(e.target.value);
                        setEditError('');
                      }}
                      required
                    />
                  )}
                </FormField>
                <FormField label={t('merit.points')} required>
                  {(aria) => (
                    <input
                      {...aria}
                      inputMode="numeric"
                      className="form-input tabular-nums"
                      value={editPoints}
                      onChange={(e) => {
                        setEditPoints(e.target.value);
                        setEditError('');
                      }}
                      required
                    />
                  )}
                </FormField>
                <FormField label={t('merit.guidance')}>
                  {(aria) => (
                    <input
                      {...aria}
                      maxLength={300}
                      className="form-input"
                      value={editGuidance}
                      onChange={(e) => setEditGuidance(e.target.value)}
                    />
                  )}
                </FormField>
              </form>
            </Modal>
          )}
        </div>
      )}
      <MeritLateAssistModal
        open={lateAssistOpen}
        onClose={() => setLateAssistOpen(false)}
        month={month}
      />
    </div>
  );
}

function LoadButton({
  pending,
  onClick,
  label,
}: {
  pending: boolean;
  onClick: () => void;
  label: string;
}) {
  return (
    <button type="button" className="btn-secondary" onClick={onClick} disabled={pending}>
      {pending && <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />}
      {label}
    </button>
  );
}

function FilterChip({
  pressed,
  onClick,
  children,
}: {
  pressed: boolean;
  onClick: () => void;
  children: string;
}) {
  return (
    <button
      type="button"
      aria-pressed={pressed}
      className={`min-h-11 rounded-full border px-3 text-xs transition-colors focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 sm:min-h-9 ${pressed ? 'border-[var(--foreground)] bg-[var(--foreground)] text-[var(--background)]' : 'border-[var(--border)] text-[var(--muted-foreground)] hover:text-[var(--foreground)]'}`}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

function ScoresView({
  isLargeScreen,
  loading,
  error,
  rows,
  selectedId,
  onSelect,
  onBack,
  panel,
}: {
  isLargeScreen: boolean;
  loading: boolean;
  error: string;
  rows: MeritScore[];
  selectedId: string | null;
  onSelect: (row: MeritScore) => void;
  onBack: () => void;
  panel: ReactNode;
}) {
  const { t } = useTranslation();
  if (error) {
    return (
      <div className="card">
        <EmptyState icon={Award} title={t('merit.loadFailed')} description={error} />
      </div>
    );
  }
  if (loading) {
    return (
      <div role="status" aria-label={t('common.loading')} className="grid grid-cols-1 gap-6 lg:grid-cols-5">
        <Skeleton className="h-64 w-full rounded-xl lg:col-span-2" />
        <Skeleton className="h-64 w-full rounded-xl lg:col-span-3" />
      </div>
    );
  }
  if (rows.length === 0) {
    return (
      <div className="card">
        <EmptyState icon={Award} title={t('merit.noScores')} />
      </div>
    );
  }
  const showList = isLargeScreen || !selectedId;
  const showPanel = isLargeScreen || Boolean(selectedId);
  return (
    <div className="grid grid-cols-1 gap-6 lg:grid-cols-5">
      {showList && (
        <div className="surface-panel card !p-0 overflow-hidden lg:col-span-2">
          <ul>
            {rows.map((row) => {
              const selected = selectedId === row.employee_id;
              return (
                <li
                  key={row.employee_id}
                  className="border-t border-[var(--border)] first:border-t-0"
                >
                  <button
                    type="button"
                    aria-pressed={selected}
                    className={`flex min-h-11 w-full items-center justify-between gap-3 px-4 py-3 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--ring)] ${
                      selected
                        ? 'bg-[var(--accent-soft)]'
                        : 'hover:bg-[var(--surface-subtle)]'
                    }`}
                    onClick={() => onSelect(row)}
                  >
                    <span>
                      <span className="block text-sm font-medium text-[var(--foreground)]">{row.full_name}</span>
                      <span className="block text-xs text-[var(--muted-foreground)] tabular-nums">
                        {row.employee_number}
                        {row.department ? ` · ${row.department}` : ''}
                      </span>
                    </span>
                    <span className="text-right">
                      <span className="block text-sm font-medium tabular-nums text-[var(--foreground)]">{row.score}</span>
                      <span className="block text-xs text-[var(--muted-foreground)]">
                        {t(`merit.bands.${row.band}`)}
                      </span>
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </div>
      )}
      {showPanel && (
        <div className="lg:col-span-3 space-y-3">
          {!isLargeScreen && (
            <button
              type="button"
              onClick={onBack}
              className="btn-secondary w-full justify-start"
            >
              <ArrowLeft className="w-4 h-4" aria-hidden="true" />
              {t('common.goBack')}
            </button>
          )}
          <div className="card">{panel}</div>
        </div>
      )}
    </div>
  );
}

function EntryList({
  loading,
  entries,
  itemLabel,
  onRemove,
}: {
  loading: boolean;
  entries: {
    id: string;
    item_id: string;
    item_name: string;
    occurred_on: string;
    points_applied: number;
    note: string | null;
  }[];
  itemLabel: (entry: { item_id: string; item_name: string }) => string;
  onRemove?: (id: string) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="space-y-2 border-t border-[var(--border)] pt-3">
      <h3 className="text-sm font-medium">{t('merit.entries')}</h3>
      {loading ? (
        <div role="status" aria-label={t('common.loading')} className="space-y-2 py-1">
          <Skeleton className="h-12 w-full rounded-lg" />
          <Skeleton className="h-12 w-full rounded-lg" />
        </div>
      ) : entries.length === 0 ? (
        <p className="text-sm text-[var(--muted-foreground)]">{t('merit.noEntries')}</p>
      ) : (
        <ul className="divide-y divide-[var(--border)]">
          {entries.map((entry) => (
            <li key={entry.id} className="flex items-center justify-between gap-3 py-2 text-sm">
              <span>
                <span className="block text-[var(--foreground)]">{itemLabel(entry)}</span>
                <span className="block text-xs text-[var(--muted-foreground)] tabular-nums">
                  {entry.occurred_on}
                  {entry.note ? ` · ${entry.note}` : ''}
                </span>
              </span>
              <span className="flex items-center gap-2 shrink-0">
                <span className="tabular-nums font-medium">{formatSigned(entry.points_applied)}</span>
                {onRemove && (
                  <button
                    type="button"
                    className="btn-ghost text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10"
                    title={itemLabel(entry)}
                    onClick={() => onRemove(entry.id)}
                  >
                    {t('common.delete')}
                  </button>
                )}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function CatalogList({
  items,
  canManage,
  onRate,
  onEdit,
  onToggle,
}: {
  items: MeritItem[];
  canManage: boolean;
  onRate: (item: MeritItem, points: number) => void;
  onEdit: (item: MeritItem) => void;
  onToggle: (item: MeritItem) => void;
}) {
  const { t } = useTranslation();
  const [rates, setRates] = useState<Record<string, string>>({});
  const [rateErrorId, setRateErrorId] = useState<string | null>(null);
  const groups = new Map<string, MeritItem[]>();
  const labelOf = (item: MeritItem) => sheetItemName(t, item.template_key, item.name);
  for (const item of [...items].sort(
    (a, b) => a.sort_order - b.sort_order || labelOf(a).localeCompare(labelOf(b)),
  )) {
    const list = groups.get(item.department) ?? [];
    list.push(item);
    groups.set(item.department, list);
  }
  return (
    <div className="space-y-4">
      {[...groups.entries()].map(([department, group]) => (
        <section key={department} className="card !p-0 overflow-hidden">
          <div className="section-header">
            <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--muted-foreground)]">
              {department}
            </h2>
          </div>
          <ul className="divide-y divide-[var(--border)]">
            {group.map((item) => (
              <li
                key={item.id}
                className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-sm"
              >
                <div className="min-w-0">
                  <p className={item.is_active ? '' : 'text-[var(--muted-foreground)]'}>
                    {labelOf(item)}
                  </p>
                  <p className="text-xs text-[var(--muted-foreground)]">
                    {item.polarity === 'merit'
                      ? t('merit.polarityMerit')
                      : t('merit.polarityDemerit')}
                    {sheetItemGuidance(t, item.guidance)
                      ? ` · ${sheetItemGuidance(t, item.guidance)}`
                      : ''}
                    {!item.is_active ? ` · ${t('merit.inactive')}` : ''}
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  {item.score_mode === 'per_minute' ? (
                    canManage ? (
                      <>
                        <label className="sr-only" htmlFor={`rate-${item.id}`}>
                          {t('merit.perMinuteRate')}
                        </label>
                        <input
                          id={`rate-${item.id}`}
                          inputMode="numeric"
                          className="form-input w-20 tabular-nums"
                          aria-invalid={rateErrorId === item.id || undefined}
                          aria-describedby={
                            rateErrorId === item.id ? `rate-error-${item.id}` : undefined
                          }
                          value={rates[item.id] ?? String(Math.abs(item.points))}
                          onChange={(event) => {
                            setRates((current) => ({ ...current, [item.id]: event.target.value }));
                            setRateErrorId((current) => (current === item.id ? null : current));
                          }}
                        />
                        <button
                          type="button"
                          className="btn-ghost"
                          aria-label={t('merit.saveRate', { name: labelOf(item) })}
                          onClick={() => {
                            const raw = Number(rates[item.id] ?? Math.abs(item.points));
                            if (!Number.isInteger(raw) || raw < 1 || raw > 60) {
                              setRateErrorId(item.id);
                              return;
                            }
                            setRateErrorId(null);
                            onRate(item, -raw);
                          }}
                        >
                          {t('common.save')}
                        </button>
                        {rateErrorId === item.id && (
                          <p
                            id={`rate-error-${item.id}`}
                            role="alert"
                            className="w-full text-xs text-red-600 dark:text-red-400"
                          >
                            {t('merit.quantityInvalid', { max: 60 })}
                          </p>
                        )}
                      </>
                    ) : (
                      <span className="tabular-nums text-[var(--foreground)]">
                        {formatSigned(item.points)}/min
                      </span>
                    )
                  ) : (
                    <span className="tabular-nums">{formatSigned(item.points)}</span>
                  )}
                  {canManage && (
                    <>
                      <button
                        type="button"
                        className="btn-ghost"
                        title={t('common.edit')}
                        aria-label={`${t('common.edit')} \u2014 ${labelOf(item)}`}
                        onClick={() => onEdit(item)}
                      >
                        <Pencil className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                      <button type="button" className="btn-ghost" onClick={() => onToggle(item)}>
                        {item.is_active ? t('merit.deactivate') : t('merit.restore')}
                      </button>
                    </>
                  )}
                </div>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}
