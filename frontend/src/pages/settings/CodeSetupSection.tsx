import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertTriangle,
  ListChecks,
  Loader2,
  Lock,
  Pencil,
  Plus,
  Trash2,
} from 'lucide-react';
import {
  createCodeItem,
  deleteCodeItem,
  getCodeGroups,
  getCodeItems,
  updateCodeItem,
} from '@/api/codeSetup';
import { localizeCodeLabel } from '@/hooks/useCodeItems';
import type { CodeGroup, CodeItem } from '@/types';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

function localizeGroupName(group: CodeGroup, language: string): string {
  const exact = group.labels_i18n?.[language];
  if (typeof exact === 'string' && exact.trim().length > 0) return exact;
  const base = language.split('-')[0];
  const fallback = base ? group.labels_i18n?.[base] : undefined;
  if (typeof fallback === 'string' && fallback.trim().length > 0) return fallback;
  return group.name;
}

function readMetadataString(metadata: Record<string, unknown> | undefined, key: string): string {
  const val = metadata?.[key];
  return typeof val === 'string' ? val : '';
}

export function CodeSetupSection() {
  const { t, i18n } = useTranslation();
  const toast = useToast();
  const confirm = useConfirm();
  const queryClient = useQueryClient();

  const [selectedGroupCode, setSelectedGroupCode] = useState<string>('');
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<CodeItem | null>(null);
  const [code, setCode] = useState('');
  const [label, setLabel] = useState('');
  const [labelMs, setLabelMs] = useState('');
  const [labelZhCn, setLabelZhCn] = useState('');
  const [labelZhTw, setLabelZhTw] = useState('');
  const [metaBic, setMetaBic] = useState('');
  const [metaIbgCode, setMetaIbgCode] = useState('');
  const [metaColor, setMetaColor] = useState('');
  const [sortOrder, setSortOrder] = useState('100');
  const [effectiveFrom, setEffectiveFrom] = useState('');
  const [effectiveTo, setEffectiveTo] = useState('');
  const [isActive, setIsActive] = useState(true);
  const [formError, setFormError] = useState('');

  const {
    data: groups,
    isLoading: groupsLoading,
    isError: groupsError,
    error: groupsErrObj,
    refetch: refetchGroups,
  } = useQuery({
    queryKey: ['code-groups'],
    queryFn: getCodeGroups,
  });

  const {
    data: items,
    isLoading: itemsLoading,
    isError: itemsError,
    error: itemsErrObj,
    refetch: refetchItems,
  } = useQuery({
    queryKey: ['code-items', 'admin', { includeInactive: true }],
    queryFn: () => getCodeItems({ includeInactive: true }),
  });

  const effectiveGroupCode = useMemo(() => {
    if (selectedGroupCode && groups?.some((g) => g.code === selectedGroupCode)) {
      return selectedGroupCode;
    }
    return groups?.[0]?.code ?? '';
  }, [groups, selectedGroupCode]);

  const selectedGroup = useMemo(
    () => groups?.find((g) => g.code === effectiveGroupCode) ?? null,
    [groups, effectiveGroupCode],
  );

  const groupItems = useMemo(
    () =>
      (items ?? [])
        .filter((item) => item.group_code === effectiveGroupCode)
        .sort((a, b) => a.sort_order - b.sort_order || a.label.localeCompare(b.label)),
    [items, effectiveGroupCode],
  );

  const openCreate = () => {
    setEditing(null);
    setCode('');
    setLabel('');
    setLabelMs('');
    setLabelZhCn('');
    setLabelZhTw('');
    setMetaBic('');
    setMetaIbgCode('');
    setMetaColor('');
    setSortOrder('100');
    setEffectiveFrom('');
    setEffectiveTo('');
    setIsActive(true);
    setFormError('');
    setModalOpen(true);
  };

  const openEdit = (item: CodeItem) => {
    setEditing(item);
    setCode(item.code);
    setLabel(item.label);
    setLabelMs(readMetadataString(item.labels_i18n, 'ms'));
    setLabelZhCn(readMetadataString(item.labels_i18n, 'zh-CN'));
    setLabelZhTw(readMetadataString(item.labels_i18n, 'zh-TW'));
    setMetaBic(
      readMetadataString(item.metadata, 'swift_bic') || readMetadataString(item.metadata, 'bic'),
    );
    setMetaIbgCode(readMetadataString(item.metadata, 'ibg_code'));
    setMetaColor(readMetadataString(item.metadata, 'color'));
    setSortOrder(String(item.sort_order));
    setEffectiveFrom(item.effective_from ?? '');
    setEffectiveTo(item.effective_to ?? '');
    setIsActive(item.is_active);
    setFormError('');
    setModalOpen(true);
  };

  const buildLabelsI18n = () => {
    const base: Record<string, string> = editing ? { ...editing.labels_i18n } : {};
    if (labelMs.trim()) base.ms = labelMs.trim();
    else delete base.ms;
    if (labelZhCn.trim()) base['zh-CN'] = labelZhCn.trim();
    else delete base['zh-CN'];
    if (labelZhTw.trim()) base['zh-TW'] = labelZhTw.trim();
    else delete base['zh-TW'];
    return base;
  };

  const buildMetadata = () => {
    const base: Record<string, unknown> = editing ? { ...editing.metadata } : {};
    if (effectiveGroupCode === 'MY_BANK') {
      if (metaBic.trim()) base.swift_bic = metaBic.trim().toUpperCase();
      else delete base.swift_bic;
      delete base.bic;
      if (metaIbgCode.trim()) base.ibg_code = metaIbgCode.trim();
      else delete base.ibg_code;
    } else if (effectiveGroupCode === 'TEAM_TAG' || effectiveGroupCode === 'LETTER_TYPE') {
      if (metaColor.trim()) base.color = metaColor.trim();
      else delete base.color;
    }
    return base;
  };

  const saveMutation = useMutation({
    mutationFn: async () => {
      const parsedSort = Number(sortOrder);
      const sort = Number.isFinite(parsedSort) ? Math.trunc(parsedSort) : 100;
      const labelsI18n = buildLabelsI18n();
      const metadata = buildMetadata();

      if (editing) {
        return updateCodeItem(editing.id, {
          ...(editing.is_system ? {} : { code: code.trim() }),
          label: label.trim(),
          labels_i18n: labelsI18n,
          metadata,
          sort_order: sort,
          is_active: isActive,
          effective_from: effectiveFrom || undefined,
          effective_to: effectiveTo || undefined,
          clear_effective_from: Boolean(editing.effective_from && !effectiveFrom),
          clear_effective_to: Boolean(editing.effective_to && !effectiveTo),
        });
      }
      return createCodeItem({
        group_code: effectiveGroupCode,
        code: code.trim(),
        label: label.trim(),
        labels_i18n: labelsI18n,
        metadata,
        sort_order: sort,
        effective_from: effectiveFrom || undefined,
        effective_to: effectiveTo || undefined,
      });
    },
    onSuccess: async () => {
      setModalOpen(false);
      await queryClient.invalidateQueries({ queryKey: ['code-items'] });
      toast.success(t('settings.codeSetup.saved'));
    },
    onError: (err) => {
      const msg = getErrorMessage(err, t('settings.codeSetup.saveFailed'));
      setFormError(msg);
      toast.error(msg);
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteCodeItem(id),
    onSuccess: async (res) => {
      await queryClient.invalidateQueries({ queryKey: ['code-items'] });
      toast.success(
        res.deactivated
          ? t('settings.codeSetup.deactivated')
          : t('settings.codeSetup.deleted'),
      );
    },
    onError: (err) =>
      toast.error(getErrorMessage(err, t('settings.codeSetup.deleteFailed'))),
  });

  const handleDelete = async (item: CodeItem) => {
    const ok = await confirm({
      title: t('settings.codeSetup.deleteTitle'),
      description: t('settings.codeSetup.deleteConfirm', { name: item.label }),
      confirmLabel: t('common.delete'),
      variant: 'danger',
    });
    if (ok) deleteMutation.mutate(item.id);
  };

  const isLoading = groupsLoading || itemsLoading;
  const isError = groupsError || itemsError;

  return (
    <div className="space-y-4">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
        <div>
          <h2 className="section-title">{t('settings.sections.code_setup.label')}</h2>
          <p className="text-sm text-gray-600 dark:text-slate-300 mt-1">
            {t('settings.sections.code_setup.description')}
          </p>
        </div>
        {selectedGroup?.is_user_editable && (
          <button type="button" onClick={openCreate} className="btn-primary shrink-0">
            <Plus className="w-4 h-4" aria-hidden="true" />
            {t('settings.codeSetup.add')}
          </button>
        )}
      </div>

      {isLoading ? (
        <div role="status" aria-label={t('common.loading')} className="card space-y-3">
          <Skeleton className="h-10 w-full" />
          <Skeleton className="h-10 w-full" />
          <Skeleton className="h-10 w-full" />
        </div>
      ) : isError ? (
        <div className="card">
          <EmptyState
            compact
            icon={AlertTriangle}
            title={t('settings.codeSetup.loadFailed')}
            description={getErrorMessage(groupsErrObj ?? itemsErrObj, t('common.error'))}
            action={
              <button
                type="button"
                onClick={() => {
                  void refetchGroups();
                  void refetchItems();
                }}
                className="btn-secondary"
              >
                {t('common.retry')}
              </button>
            }
          />
        </div>
      ) : !groups?.length ? (
        <div className="card">
          <EmptyState
            compact
            icon={ListChecks}
            title={t('settings.codeSetup.emptyGroupsTitle')}
            description={t('settings.codeSetup.emptyGroupsDescription')}
          />
        </div>
      ) : (
        <div className="space-y-4">
          <div className="card !p-3">
            <div className="flex flex-wrap gap-2">
              {groups.map((g) => {
                const active = g.code === effectiveGroupCode;
                return (
                  <button
                    key={g.code}
                    type="button"
                    onClick={() => setSelectedGroupCode(g.code)}
                    className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors ${
                      active
                        ? 'bg-[var(--accent-1)] text-white'
                        : 'bg-gray-100 dark:bg-slate-800 text-gray-700 dark:text-slate-300 hover:bg-gray-200 dark:hover:bg-slate-700'
                    }`}
                  >
                    {!g.is_user_editable && <Lock className="w-3 h-3" aria-hidden="true" />}
                    <span>{localizeGroupName(g, i18n.language)}</span>
                  </button>
                );
              })}
            </div>
          </div>

          {selectedGroup && !selectedGroup.is_user_editable && (
            <div className="flex items-start gap-2.5 rounded-xl border border-blue-200 dark:border-blue-900/50 bg-blue-50/70 dark:bg-blue-950/30 px-4 py-3 text-xs text-blue-800 dark:text-blue-200">
              <Lock className="w-4 h-4 shrink-0 mt-0.5" aria-hidden="true" />
              <span>{t('settings.codeSetup.systemReadOnlyNote')}</span>
            </div>
          )}

          {groupItems.length === 0 ? (
            <div className="card">
              <EmptyState
                compact
                icon={ListChecks}
                title={t('settings.codeSetup.emptyItemsTitle')}
                description={t('settings.codeSetup.emptyItemsDescription')}
              />
            </div>
          ) : (
            <div className="card overflow-x-auto !p-0">
              <table className="min-w-full divide-y divide-gray-100 dark:divide-slate-800 text-sm">
                <thead className="bg-gray-50/80 dark:bg-slate-800/60 text-xs uppercase text-gray-500 dark:text-slate-400">
                  <tr>
                    <th className="px-4 py-3 text-left font-semibold">{t('settings.codeSetup.cols.code')}</th>
                    <th className="px-4 py-3 text-left font-semibold">{t('settings.codeSetup.cols.label')}</th>
                    <th className="px-4 py-3 text-left font-semibold">{t('settings.codeSetup.cols.details')}</th>
                    <th className="px-4 py-3 text-right font-semibold">{t('settings.codeSetup.cols.sortOrder')}</th>
                    <th className="px-4 py-3 text-left font-semibold">{t('common.status')}</th>
                    {selectedGroup?.is_user_editable && (
                      <th className="px-4 py-3 text-right font-semibold">{t('common.actions')}</th>
                    )}
                  </tr>
                </thead>
                <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
                  {groupItems.map((item) => {
                    const bic =
                      readMetadataString(item.metadata, 'swift_bic') ||
                      readMetadataString(item.metadata, 'bic');
                    const ibg = readMetadataString(item.metadata, 'ibg_code');
                    const iso = readMetadataString(item.metadata, 'iso_code');
                    const color = readMetadataString(item.metadata, 'color');
                    return (
                      <tr key={item.id} className="hover:bg-gray-50/50 dark:hover:bg-slate-800/30">
                        <td className="px-4 py-3 font-mono text-xs text-gray-700 dark:text-slate-300">
                          {item.code}
                        </td>
                        <td className="px-4 py-3">
                          <div className="flex items-center gap-2">
                            <span className="font-medium text-gray-900 dark:text-slate-100">
                              {localizeCodeLabel(item, i18n.language)}
                            </span>
                            {item.is_system && (
                              <span className="inline-flex items-center rounded-full bg-slate-100 dark:bg-slate-800 px-2 py-0.5 text-[11px] font-medium text-slate-600 dark:text-slate-300">
                                {t('settings.codeSetup.systemBadge')}
                              </span>
                            )}
                          </div>
                          {localizeCodeLabel(item, i18n.language) !== item.label && (
                            <p className="text-xs text-gray-500 dark:text-slate-400 mt-0.5">{item.label}</p>
                          )}
                        </td>
                        <td className="px-4 py-3">
                          <div className="flex flex-wrap gap-1.5 text-xs">
                            {bic && (
                              <span className="inline-flex items-center rounded bg-gray-100 dark:bg-slate-800 px-1.5 py-0.5 font-mono text-gray-700 dark:text-slate-300">
                                {t('settings.codeSetup.meta.bicShort')}: {bic}
                              </span>
                            )}
                            {ibg && (
                              <span className="inline-flex items-center rounded bg-gray-100 dark:bg-slate-800 px-1.5 py-0.5 font-mono text-gray-700 dark:text-slate-300">
                                {t('settings.codeSetup.meta.ibgShort')}: {ibg}
                              </span>
                            )}
                            {iso && (
                              <span className="inline-flex items-center rounded bg-gray-100 dark:bg-slate-800 px-1.5 py-0.5 font-mono text-gray-700 dark:text-slate-300">
                                {iso}
                              </span>
                            )}
                            {color && (
                              <span className="inline-flex items-center rounded bg-gray-100 dark:bg-slate-800 px-1.5 py-0.5 text-gray-700 dark:text-slate-300">
                                {color}
                              </span>
                            )}
                            {(item.effective_from || item.effective_to) && (
                              <span className="inline-flex items-center rounded bg-blue-50 dark:bg-blue-500/15 px-1.5 py-0.5 font-mono text-blue-700 dark:text-blue-300 tabular-nums">
                                {item.effective_from ?? '...'} – {item.effective_to ?? '...'}
                              </span>
                            )}
                          </div>
                        </td>
                        <td className="px-4 py-3 text-right tabular-nums text-gray-700 dark:text-slate-300">
                          {item.sort_order}
                        </td>
                        <td className="px-4 py-3">
                          <span
                            className={`inline-flex items-center rounded-full px-2 py-0.5 text-xs font-medium ${
                              item.is_active
                                ? 'bg-emerald-50 dark:bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
                                : 'bg-gray-100 dark:bg-slate-800 text-gray-600 dark:text-slate-400'
                            }`}
                          >
                            {item.is_active ? t('common.active') : t('common.inactive')}
                          </span>
                        </td>
                        {selectedGroup?.is_user_editable && (
                          <td className="px-4 py-3 text-right whitespace-nowrap">
                            {item.company_id !== null ? (
                              <div className="inline-flex items-center gap-1.5">
                                <button
                                  type="button"
                                  onClick={() => openEdit(item)}
                                  className="btn-secondary !min-h-8 !py-1 !px-2.5 !text-xs"
                                >
                                  <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                                  {t('common.edit')}
                                </button>
                                <button
                                  type="button"
                                  onClick={() => void handleDelete(item)}
                                  disabled={deleteMutation.isPending}
                                  className="btn-secondary !min-h-8 !py-1 !px-2.5 !text-xs text-red-600 dark:text-red-400"
                                >
                                  <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                                  {t('common.delete')}
                                </button>
                              </div>
                            ) : (
                              <span className="text-xs text-gray-400 dark:text-slate-500">
                                {t('settings.codeSetup.systemDefault')}
                              </span>
                            )}
                          </td>
                        )}
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </div>
      )}

      <Modal
        open={modalOpen}
        onClose={() => setModalOpen(false)}
        title={editing ? t('settings.codeSetup.editTitle') : t('settings.codeSetup.createTitle')}
        maxWidth="max-w-lg"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            setFormError('');
            saveMutation.mutate();
          }}
          className="space-y-4"
        >
          {formError && (
            <div role="alert" className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-xl border border-red-100 dark:border-red-500/25">
              {formError}
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <FormField label={t('settings.codeSetup.fields.code')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={code}
                  onChange={(e) => setCode(e.target.value)}
                  disabled={Boolean(editing?.is_system)}
                  className="form-input font-mono disabled:opacity-60"
                  required
                />
              )}
            </FormField>
            <FormField label={t('settings.codeSetup.fields.sortOrder')}>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  value={sortOrder}
                  onChange={(e) => setSortOrder(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
          </div>

          <FormField label={t('settings.codeSetup.fields.label')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={label}
                onChange={(e) => setLabel(e.target.value)}
                className="form-input"
                required
              />
            )}
          </FormField>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <FormField label={t('settings.codeSetup.fields.labelMs')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={labelMs}
                  onChange={(e) => setLabelMs(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('settings.codeSetup.fields.labelZhCn')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={labelZhCn}
                  onChange={(e) => setLabelZhCn(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('settings.codeSetup.fields.labelZhTw')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={labelZhTw}
                  onChange={(e) => setLabelZhTw(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
          </div>

          {effectiveGroupCode === 'MY_BANK' && (
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <FormField label={t('settings.codeSetup.fields.bic')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    value={metaBic}
                    onChange={(e) => setMetaBic(e.target.value)}
                    className="form-input font-mono"
                    placeholder="MBBEMYKL"
                  />
                )}
              </FormField>
              <FormField label={t('settings.codeSetup.fields.ibgCode')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    value={metaIbgCode}
                    onChange={(e) => setMetaIbgCode(e.target.value)}
                    className="form-input font-mono"
                    placeholder="27"
                  />
                )}
              </FormField>
            </div>
          )}

          {(effectiveGroupCode === 'TEAM_TAG' || effectiveGroupCode === 'LETTER_TYPE') && (
            <FormField label={t('settings.codeSetup.fields.color')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={metaColor}
                  onChange={(e) => setMetaColor(e.target.value)}
                  className="form-input"
                  placeholder="blue"
                />
              )}
            </FormField>
          )}

          {editing && (
            <label className="inline-flex items-center gap-2 text-sm text-gray-700 dark:text-slate-300">
              <input
                type="checkbox"
                checked={isActive}
                onChange={(e) => setIsActive(e.target.checked)}
                className="h-4 w-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
              />
              {t('common.active')}
            </label>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <FormField label={t('settings.codeSetup.fields.effectiveFrom')}>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={effectiveFrom}
                  onChange={(e) => setEffectiveFrom(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={t('settings.codeSetup.fields.effectiveTo')}>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={effectiveTo}
                  min={effectiveFrom || undefined}
                  onChange={(e) => setEffectiveTo(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
          </div>

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setModalOpen(false)}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={saveMutation.isPending}
              className="btn-primary"
            >
              {saveMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {editing ? t('common.save') : t('common.create')}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
