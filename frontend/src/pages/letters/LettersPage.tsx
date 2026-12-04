import { useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { keepPreviousData, useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, AtSign, ChevronDown, Clock, Eye, FileText, Loader2, Mail, Pencil, Plus, Trash2, Users } from 'lucide-react';
import { getEmailTemplates, createEmailTemplate, updateEmailTemplate, deleteEmailTemplate, sendLetter, previewLetter, getEmailLogs } from '@/api/email';
import { getEmployee } from '@/api/employees';
import { EmployeePicker } from '@/components/employees/EmployeePicker';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useAuth } from '@/context/AuthContext';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { useConfirm } from '@/lib/confirm';
import { SUPER_ADMIN_ROLES, hasAnyRole } from '@/lib/roles';
import { usePermissions } from '@/hooks/usePermissions';
import { useToast } from '@/lib/toast';
import { useUnsavedChanges } from '@/hooks/useUnsavedChanges';
import { formatDate, getErrorMessage } from '@/lib/utils';
import type { EmailLog, EmailTemplate, LetterType, PreviewLetterResponse } from '@/types';
import { DEFAULT_TEMPLATES, HISTORY_PER_PAGE, LETTER_TYPE_VALUES, MERGE_VARIABLES, type LetterTab, type RecipientMode } from './letterConfig';
import { StatusBadge } from './LetterStatusBadge';
import { LetterPreviewModal } from './LetterPreviewModal';
import { LetterTemplateModal } from './LetterTemplateModal';

export function LettersPage() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const queryClient = useQueryClient();
  const { user } = useAuth();
  const { can } = usePermissions();
  const templateFormId = useId();
  const bodyTextareaRef = useRef<HTMLTextAreaElement>(null);
  const isDesktop = useMediaQuery('(min-width: 1024px)', true);

  const canSendLetters = can('send_letters');
  const canManageTemplates = can('manage_email_templates');
  const canViewEmailLogs = can('view_email_logs');
  const canViewEmployees = can('view_employees');
  const canUseCustomEmail = can('manage_employees') || hasAnyRole(user, SUPER_ADMIN_ROLES);
  const canPreview = canSendLetters || canManageTemplates;

  const availableTabs: LetterTab[] = [
    ...(canPreview ? (['compose'] as const) : []),
    ...(canViewEmailLogs ? (['history'] as const) : []),
    'templates',
  ];

  const [tab, setTab] = useState<LetterTab>(() => availableTabs[0]);
  const activeTab: LetterTab = availableTabs.includes(tab) ? tab : availableTabs[0];

  const [selectedType, setSelectedType] = useState<LetterType>('general');
  const [recipientMode, setRecipientMode] = useState<RecipientMode>('employee');
  const effectiveRecipientMode: RecipientMode = canUseCustomEmail ? recipientMode : 'employee';
  const [selectedEmployee, setSelectedEmployee] = useState('');
  const [customEmail, setCustomEmail] = useState('');
  const [customName, setCustomName] = useState('');
  const [subject, setSubject] = useState(DEFAULT_TEMPLATES.general.subject);
  const [bodyHtml, setBodyHtml] = useState(DEFAULT_TEMPLATES.general.body);
  const [seedBaseline, setSeedBaseline] = useState({
    subject: DEFAULT_TEMPLATES.general.subject,
    body: DEFAULT_TEMPLATES.general.body,
  });
  const [loadedTemplateId, setLoadedTemplateId] = useState<string | undefined>(undefined);
  const [preview, setPreview] = useState<PreviewLetterResponse | null>(null);
  const [showPreview, setShowPreview] = useState(false);

  // Template modal (create from compose or edit existing template)
  const [templateModalMode, setTemplateModalMode] = useState<'create' | 'edit' | null>(null);
  const [editingTemplate, setEditingTemplate] = useState<EmailTemplate | null>(null);
  const [templateName, setTemplateName] = useState('');
  const [templateSubject, setTemplateSubject] = useState('');
  const [templateBodyHtml, setTemplateBodyHtml] = useState('');
  const [templateFormError, setTemplateFormError] = useState('');
  const [deletingTemplateId, setDeletingTemplateId] = useState<string | null>(null);
  const [historyPage, setHistoryPage] = useState(1);

  const isComposeDirty =
    canPreview &&
    (subject !== seedBaseline.subject || bodyHtml !== seedBaseline.body) &&
    (subject.trim().length > 0 || bodyHtml.trim().length > 0);
  useUnsavedChanges(isComposeDirty);

  // One employee, fetched by id — the picker resolves the choice, and this is
  // only here for the "no email on file" warning below.
  const {
    data: selectedEmp,
    isFetching: selectedEmpLoading,
    isError: selectedEmpError,
    error: selectedEmpErrorObj,
    refetch: refetchSelectedEmp,
  } = useQuery({
    queryKey: ['employee', selectedEmployee],
    queryFn: () => getEmployee(selectedEmployee),
    enabled: Boolean(selectedEmployee) && canPreview && canViewEmployees,
  });

  const {
    data: templates,
    isLoading: templatesLoading,
    isError: templatesError,
    error: templatesErrorObj,
    refetch: refetchTemplates,
  } = useQuery({
    queryKey: ['emailTemplates'],
    queryFn: () => getEmailTemplates(),
  });

  const {
    data: logs,
    isLoading: logsLoading,
    isError: logsError,
    error: logsErrorObj,
    refetch: refetchLogs,
  } = useQuery({
    queryKey: ['emailLogs', historyPage],
    queryFn: () => getEmailLogs({ page: historyPage, per_page: HISTORY_PER_PAGE }),
    placeholderData: keepPreviousData,
    enabled: canViewEmailLogs,
  });

  const sendMutation = useMutation({
    mutationFn: sendLetter,
    // A refused send still writes an email_logs row, and that row is the
    // evidence of the attempt — so History refreshes either way, not only on
    // success.
    onSettled: () => {
      queryClient.invalidateQueries({ queryKey: ['emailLogs'] });
    },
    onSuccess: (data) => {
      if (data.status !== 'sent' && data.status !== 'pending') return;
      if (data.status === 'pending') {
        toast.info(t('letters.queuedForRetry'));
      } else {
        toast.success(t('letters.sendSuccess'));
      }
      setShowPreview(false);
      setPreview(null);
      setSelectedEmployee('');
      setCustomEmail('');
      setCustomName('');
      setSeedBaseline({ subject, body: bodyHtml });
    },
  });

  const previewMutation = useMutation({
    mutationFn: previewLetter,
    onSuccess: (data) => {
      // Reopening the preview must not still show the previous attempt's error.
      sendMutation.reset();
      setPreview(data);
      setShowPreview(true);
    },
  });

  const saveTemplateMutation = useMutation({
    mutationFn: createEmailTemplate,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['emailTemplates'] });
      setTemplateModalMode(null);
      setTemplateName('');
      toast.success(t('letters.templateSaved'));
    },
  });

  const updateTemplateMutation = useMutation({
    mutationFn: ({ id, name, subject: nextSubject, body_html }: { id: string; name: string; subject: string; body_html: string }) =>
      updateEmailTemplate(id, { name, subject: nextSubject, body_html }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['emailTemplates'] });
      setTemplateModalMode(null);
      setEditingTemplate(null);
      toast.success(t('letters.templateSaved'));
    },
  });

  const deleteTemplateMutation = useMutation({
    mutationFn: deleteEmailTemplate,
    onMutate: (id) => setDeletingTemplateId(id),
    onSuccess: (_data, deletedId) => {
      if (loadedTemplateId === deletedId) {
        setLoadedTemplateId(undefined);
      }
      queryClient.invalidateQueries({ queryKey: ['emailTemplates'] });
      toast.success(t('letters.templateDeleted'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('letters.templateDeleteFailed'))),
    onSettled: () => setDeletingTemplateId(null),
  });

  const confirmOverwriteIfDirty = async () => {
    if (!isComposeDirty) return true;
    return confirmDialog({
      title: t('letters.replaceDraftTitle'),
      description: t('letters.replaceDraftConfirm'),
      confirmLabel: t('ux.confirm.proceed'),
      variant: 'warning',
    });
  };

  const handleTypeChange = async (type: LetterType) => {
    if (type === selectedType && !loadedTemplateId) return;
    const ok = await confirmOverwriteIfDirty();
    if (!ok) return;
    const nextSubject = DEFAULT_TEMPLATES[type].subject;
    const nextBody = DEFAULT_TEMPLATES[type].body;
    setSelectedType(type);
    setSubject(nextSubject);
    setBodyHtml(nextBody);
    setSeedBaseline({ subject: nextSubject, body: nextBody });
    setLoadedTemplateId(undefined);
  };

  const handleLoadTemplate = async (template: EmailTemplate) => {
    const ok = await confirmOverwriteIfDirty();
    if (!ok) return;
    setSelectedType(template.letter_type);
    setSubject(template.subject);
    setBodyHtml(template.body_html);
    setSeedBaseline({ subject: template.subject, body: template.body_html });
    setLoadedTemplateId(template.id);
    setTab('compose');
  };

  const insertMergeVariable = (variable: string) => {
    const el = bodyTextareaRef.current;
    if (!el) {
      setBodyHtml((prev) => `${prev}${variable}`);
      return;
    }
    const start = el.selectionStart ?? bodyHtml.length;
    const end = el.selectionEnd ?? bodyHtml.length;
    const next = bodyHtml.slice(0, start) + variable + bodyHtml.slice(end);
    setBodyHtml(next);
    window.requestAnimationFrame(() => {
      el.focus();
      const pos = start + variable.length;
      el.setSelectionRange(pos, pos);
    });
  };

  const openSaveTemplateModal = () => {
    saveTemplateMutation.reset();
    updateTemplateMutation.reset();
    setTemplateFormError('');
    setEditingTemplate(null);
    setTemplateName('');
    setTemplateSubject(subject);
    setTemplateBodyHtml(bodyHtml);
    setTemplateModalMode('create');
  };

  const openEditTemplateModal = (tpl: EmailTemplate) => {
    saveTemplateMutation.reset();
    updateTemplateMutation.reset();
    setTemplateFormError('');
    setEditingTemplate(tpl);
    setTemplateName(tpl.name);
    setTemplateSubject(tpl.subject);
    setTemplateBodyHtml(tpl.body_html);
    setTemplateModalMode('edit');
  };

  const trimmedCustomEmail = customEmail.trim();
  const hasInvalidCustomEmail =
    effectiveRecipientMode === 'custom' &&
    trimmedCustomEmail.length > 0 &&
    !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(trimmedCustomEmail);
  const hasValidRecipient =
    effectiveRecipientMode === 'employee'
      ? Boolean(canViewEmployees && selectedEmployee && selectedEmp?.email)
      : canUseCustomEmail && /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(trimmedCustomEmail);

  const canSend = canSendLetters && hasValidRecipient && subject.trim().length > 0 && bodyHtml.trim().length > 0;
  const canSubmitPreview = canPreview && hasValidRecipient && subject.trim().length > 0 && bodyHtml.trim().length > 0;

  const handlePreview = () => {
    if (!hasValidRecipient || !subject.trim() || !bodyHtml.trim() || !canPreview) return;
    if (effectiveRecipientMode === 'employee') {
      previewMutation.mutate({
        employee_id: selectedEmployee,
        subject: subject.trim(),
        body_html: bodyHtml,
      });
    } else {
      previewMutation.mutate({
        recipient_email: trimmedCustomEmail,
        recipient_name: customName.trim() || undefined,
        subject: subject.trim(),
        body_html: bodyHtml,
      });
    }
  };

  const handleSend = () => {
    if (!canSend) return;
    if (effectiveRecipientMode === 'employee') {
      sendMutation.mutate({
        employee_id: selectedEmployee,
        letter_type: selectedType,
        subject: subject.trim(),
        body_html: bodyHtml,
        template_id: loadedTemplateId,
      });
    } else {
      sendMutation.mutate({
        recipient_email: trimmedCustomEmail,
        recipient_name: customName.trim() || undefined,
        letter_type: selectedType,
        subject: subject.trim(),
        body_html: bodyHtml,
        template_id: loadedTemplateId,
      });
    }
  };

  const historyColumns: Column<EmailLog>[] = [
    {
      key: 'date',
      header: t('common.date'),
      render: (log) => <span className="text-gray-500 dark:text-slate-400 whitespace-nowrap tabular-nums">{formatDate(log.created_at)}</span>,
    },
    {
      key: 'type',
      header: t('letters.type'),
      render: (log) => (
        <span className="px-2 py-0.5 rounded-full text-xs font-medium bg-gray-100 dark:bg-slate-800 text-gray-700 dark:text-slate-300 whitespace-nowrap">
          {t(`letters.types.${log.letter_type}`, { defaultValue: log.letter_type })}
        </span>
      ),
    },
    {
      key: 'recipient',
      primary: true,
      header: t('letters.recipient'),
      render: (log) => (
        <div className="min-w-0">
          <p className="font-medium text-gray-900 dark:text-slate-100 truncate">{log.recipient_name || '\u2014'}</p>
          <p className="text-xs text-gray-500 dark:text-slate-400 truncate">{log.recipient_email}</p>
        </div>
      ),
    },
    {
      key: 'subject',
      primary: true,
      header: t('letters.subject'),
      render: (log) => (
        <span className="text-gray-700 dark:text-slate-200 max-w-xs truncate block">{log.subject}</span>
      ),
    },
    {
      key: 'status',
      header: t('common.status'),
      render: (log) => (
        <div>
          <StatusBadge status={log.status} />
          {log.error_message && (
            <p className="text-xs text-red-500 dark:text-red-400 mt-1 break-words max-w-xs">{log.error_message}</p>
          )}
        </div>
      ),
    },
  ];

  const isSavingTemplate = saveTemplateMutation.isPending || updateTemplateMutation.isPending;

  return (
    <div>
      <PageHeader title={t('letters.title')} subtitle={t('letters.subtitle')} />

      {/* Tabs */}
      <div
        role="tablist"
        aria-label={t('letters.title')}
        className="flex gap-1 bg-gray-100 dark:bg-slate-800/70 p-1 rounded-xl mb-6 w-full sm:w-fit max-w-full overflow-x-auto scrollbar-thin"
      >
        {availableTabs.map((tabKey) => (
          <button
            type="button"
            role="tab"
            key={tabKey}
            aria-selected={activeTab === tabKey}
            onClick={() => setTab(tabKey)}
            className={`min-h-11 sm:min-h-0 px-4 py-2 rounded-lg text-sm font-medium transition-colors capitalize whitespace-nowrap shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
              activeTab === tabKey
                ? 'bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 shadow-sm'
                : 'text-gray-600 dark:text-slate-400 hover:text-gray-900 dark:hover:text-slate-200'
            }`}
          >
            {tabKey === 'compose' && (
              <span className="flex items-center gap-1.5">
                <Mail className="w-4 h-4" aria-hidden="true" />
                {t('letters.tabs.compose')}
              </span>
            )}
            {tabKey === 'history' && (
              <span className="flex items-center gap-1.5">
                <Clock className="w-4 h-4" aria-hidden="true" />
                {t('letters.tabs.history')}
                {logs?.total !== undefined && (
                  <span className="ml-0.5 px-1.5 py-0.5 text-[11px] rounded-full bg-gray-200/80 dark:bg-slate-700 text-gray-700 dark:text-slate-200 tabular-nums" aria-hidden="true">
                    {logs.total}
                  </span>
                )}
              </span>
            )}
            {tabKey === 'templates' && (
              <span className="flex items-center gap-1.5">
                <FileText className="w-4 h-4" aria-hidden="true" />
                {t('letters.tabs.templates')}
                {templates !== undefined && (
                  <span className="ml-0.5 px-1.5 py-0.5 text-[11px] rounded-full bg-gray-200/80 dark:bg-slate-700 text-gray-700 dark:text-slate-200 tabular-nums" aria-hidden="true">
                    {templates.length}
                  </span>
                )}
              </span>
            )}
          </button>
        ))}
      </div>

      {/* ── Compose Tab ── */}
      {activeTab === 'compose' && canPreview && (
        <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
          {/* Left: Compose form */}
          <div className="lg:col-span-2 space-y-4">
            {/* Letter Type */}
            <div className="card p-4 sm:p-6">
              <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100 mb-3">{t('letters.type')}</h2>
              <div className="grid grid-cols-2 xl:grid-cols-3 gap-2 sm:gap-2.5">
                {LETTER_TYPE_VALUES.map((ltv) => (
                  <button
                    type="button"
                    key={ltv}
                    aria-pressed={selectedType === ltv}
                    onClick={() => { void handleTypeChange(ltv); }}
                    className={`min-h-11 text-left p-2.5 sm:p-3 rounded-xl border-2 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                      selectedType === ltv
                        ? 'border-[var(--accent-1)] bg-[var(--accent-soft)]'
                        : 'border-gray-100 dark:border-slate-800 hover:border-gray-200 dark:hover:border-slate-700'
                    }`}
                  >
                    <p className="text-sm font-medium text-gray-900 dark:text-slate-100">{t(`letters.types.${ltv}`)}</p>
                    <p className="text-xs text-gray-500 dark:text-slate-400 mt-0.5 line-clamp-2">{t(`letters.types.${ltv}Description`)}</p>
                  </button>
                ))}
              </div>
            </div>

            {/* Recipient */}
            <div className="card p-5 sm:p-6">
              <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
                <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100">{t('letters.recipient')}</h2>
                {canUseCustomEmail && (
                  <div className="flex gap-1 bg-gray-100 dark:bg-slate-800 p-0.5 rounded-lg">
                    <button
                      type="button"
                      aria-pressed={effectiveRecipientMode === 'employee'}
                      onClick={() => setRecipientMode('employee')}
                      className={`min-h-11 sm:min-h-9 flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                        effectiveRecipientMode === 'employee'
                          ? 'bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 shadow-sm'
                          : 'text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-slate-200'
                      }`}
                    >
                      <Users className="w-3.5 h-3.5" aria-hidden="true" />
                      {t('common.employee')}
                    </button>
                    <button
                      type="button"
                      aria-pressed={effectiveRecipientMode === 'custom'}
                      onClick={() => setRecipientMode('custom')}
                      className={`min-h-11 sm:min-h-9 flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                        effectiveRecipientMode === 'custom'
                          ? 'bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 shadow-sm'
                          : 'text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-slate-200'
                      }`}
                    >
                      <AtSign className="w-3.5 h-3.5" aria-hidden="true" />
                      {t('letters.customEmail')}
                    </button>
                  </div>
                )}
              </div>

              {effectiveRecipientMode === 'employee' ? (
                !canViewEmployees ? (
                  <p className="text-sm text-gray-500 dark:text-slate-400">
                    {t('teams.employeeDirectoryRequired')}
                  </p>
                ) : (
                  <>
                    {/* `isActive={null}` — a termination or an EA-form letter is
                        routinely addressed to someone who has already left. */}
                    <FormField label={t('common.employee')} required>
                      {(aria) => (
                        <EmployeePicker
                          {...aria}
                          value={selectedEmployee}
                          onChange={(id) => setSelectedEmployee(id)}
                          isActive={null}
                          placeholder={t('letters.searchEmployee')}
                        />
                      )}
                    </FormField>
                    {selectedEmployee && selectedEmpLoading && !selectedEmp && (
                      <p role="status" className="text-xs text-gray-500 dark:text-slate-400 mt-2 flex items-center gap-1.5">
                        <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                        {t('common.loading')}
                      </p>
                    )}
                    {selectedEmployee && selectedEmpError && (
                      <div role="alert" className="mt-2 flex items-center justify-between gap-2 rounded-lg border border-red-200 dark:border-red-500/30 bg-red-50 dark:bg-red-500/10 px-3 py-2 text-xs text-red-700 dark:text-red-300">
                        <span>{getErrorMessage(selectedEmpErrorObj, t('letters.employeeLoadFailed'))}</span>
                        <button type="button" onClick={() => void refetchSelectedEmp()} className="min-h-11 sm:min-h-0 px-2 font-medium underline shrink-0">
                          {t('common.retry')}
                        </button>
                      </div>
                    )}
                    {selectedEmp && !selectedEmp.email && (
                      <p className="text-xs text-red-600 dark:text-red-400 mt-2">{t('letters.noEmailOnFile')}</p>
                    )}
                    {selectedEmp?.email && (
                      <p className="text-xs text-gray-500 dark:text-slate-400 mt-2">{t('common.email')}: {selectedEmp.email}</p>
                    )}
                  </>
                )
              ) : (
                <div className="space-y-3">
                  <FormField
                    label={t('common.email')}
                    required
                    error={hasInvalidCustomEmail ? t('validation.email') : undefined}
                  >
                    {(aria) => (
                      <input
                        {...aria}
                        type="email"
                        value={customEmail}
                        onChange={(e) => setCustomEmail(e.target.value)}
                        // i18n-ok: email-format example
                        placeholder="recipient@example.com"
                        className="form-input"
                      />
                    )}
                  </FormField>
                  <FormField label={t('letters.recipientNameOptional')}>
                    {(aria) => (
                      <input
                        {...aria}
                        type="text"
                        value={customName}
                        onChange={(e) => setCustomName(e.target.value)}
                        // i18n-ok: example name
                        placeholder="John Doe"
                        className="form-input"
                      />
                    )}
                  </FormField>
                </div>
              )}
            </div>

            {/* Subject & Body */}
            <div className="card p-5 sm:p-6 space-y-4">
              <FormField label={t('letters.subject')} required>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    value={subject}
                    onChange={(e) => setSubject(e.target.value)}
                    className="form-input"
                    placeholder={t('letters.subjectPlaceholder')}
                  />
                )}
              </FormField>

              <div>
                <p className="text-xs font-medium text-gray-500 dark:text-slate-400 mb-1.5">
                  {t('letters.insertVariable')}
                </p>
                <div className="flex flex-wrap gap-1.5">
                  {MERGE_VARIABLES.map((token) => (
                    <button
                      type="button"
                      key={token}
                      onClick={() => insertMergeVariable(token)}
                      className="min-h-11 sm:min-h-0 text-xs font-mono px-2.5 py-1.5 sm:py-1 rounded-md bg-gray-100 dark:bg-slate-800 text-gray-700 dark:text-slate-200 hover:bg-gray-200 dark:hover:bg-slate-700 border border-gray-200 dark:border-slate-700 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                    >
                      {token}
                    </button>
                  ))}
                </div>
              </div>

              <FormField label={t('letters.bodyHtml')} required>
                {(aria) => (
                  <textarea
                    {...aria}
                    ref={bodyTextareaRef}
                    value={bodyHtml}
                    onChange={(e) => setBodyHtml(e.target.value)}
                    rows={12}
                    className="form-input font-mono sm:text-sm"
                  />
                )}
              </FormField>

              {previewMutation.isError && (
                <div role="alert" className="bg-red-50 dark:bg-red-500/10 text-red-600 dark:text-red-300 text-sm px-4 py-3 rounded-lg border border-red-200 dark:border-red-500/30">
                  {getErrorMessage(previewMutation.error, t('letters.previewFailed'))}
                </div>
              )}

              {/* Action buttons */}
              <div className="flex flex-wrap gap-3">
                <button
                  type="button"
                  onClick={handlePreview}
                  disabled={!canSubmitPreview || previewMutation.isPending}
                  className="btn-primary w-full sm:w-auto"
                >
                  {previewMutation.isPending ? (
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <Eye className="w-4 h-4" aria-hidden="true" />
                  )}
                  {previewMutation.isPending ? t('common.loading') : t('letters.preview')}
                </button>
                {canManageTemplates && (
                  <button
                    type="button"
                    onClick={openSaveTemplateModal}
                    disabled={!subject.trim() || !bodyHtml.trim()}
                    className="btn-secondary w-full sm:w-auto"
                  >
                    <Plus className="w-4 h-4" aria-hidden="true" />
                    {t('letters.saveAsTemplate')}
                  </button>
                )}
              </div>
            </div>
          </div>

          {/* Right: Quick templates sidebar (collapsed at top on phones so template loading stays 1 tap) */}
          <div className="space-y-4 order-first lg:order-none lg:sticky lg:top-20 lg:self-start">
            <details open={isDesktop} className="card p-4 sm:p-6 group">
              <summary className="min-h-11 sm:min-h-0 flex items-center justify-between gap-2 cursor-pointer list-none">
                <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100 flex items-center gap-2">
                  <span>{t('letters.savedTemplates')}</span>
                  {templates && templates.length > 0 && (
                    <span className="lg:hidden px-1.5 py-0.5 text-[11px] rounded-full bg-gray-100 dark:bg-slate-800 text-gray-600 dark:text-slate-300 tabular-nums">
                      {templates.length}
                    </span>
                  )}
                </h2>
                <ChevronDown className="w-4 h-4 text-gray-400 dark:text-slate-500 lg:hidden transition-transform group-open:rotate-180" aria-hidden="true" />
              </summary>
              <div className="mt-3">
                {templatesLoading ? (
                  <div role="status" aria-label={t('common.loading')} className="space-y-2.5">
                    <Skeleton className="h-14 w-full rounded-xl" />
                    <Skeleton className="h-14 w-full rounded-xl" />
                    <Skeleton className="h-14 w-full rounded-xl" />
                  </div>
                ) : templatesError ? (
                  <EmptyState
                    compact
                    icon={AlertTriangle}
                    title={t('letters.templatesLoadFailed')}
                    description={getErrorMessage(templatesErrorObj)}
                    action={
                      <button type="button" onClick={() => refetchTemplates()} className="btn-secondary sm:!text-xs">
                        {t('common.retry')}
                      </button>
                    }
                  />
                ) : (!templates || templates.length === 0) ? (
                  <EmptyState compact icon={FileText} title={t('letters.noSavedTemplates')} />
                ) : (
                  <div className="space-y-2">
                    {templates.map((tpl) => {
                      const isActive = tpl.id === loadedTemplateId;
                      return (
                        <button
                          type="button"
                          key={tpl.id}
                          aria-current={isActive ? 'true' : undefined}
                          onClick={() => { void handleLoadTemplate(tpl); }}
                          className={`min-h-11 w-full text-left p-3 rounded-xl border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                            isActive
                              ? 'border-[var(--accent-1)] bg-[var(--accent-soft)]'
                              : 'border-gray-100 dark:border-slate-800 hover:border-gray-200 dark:hover:border-slate-700 hover:bg-gray-50 dark:hover:bg-slate-800/70'
                          }`}
                        >
                          <p className="text-sm font-medium text-gray-900 dark:text-slate-100 truncate">{tpl.name}</p>
                          <p className="text-xs text-gray-500 dark:text-slate-400 mt-0.5">{t(`letters.types.${tpl.letter_type}`, { defaultValue: tpl.letter_type })}</p>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            </details>
          </div>
        </div>
      )}

      {/* ── History Tab ── */}
      {activeTab === 'history' && (
        logsError ? (
          <EmptyState
            icon={AlertTriangle}
            title={t('letters.logsLoadFailed')}
            description={getErrorMessage(logsErrorObj, t('letters.logsLoadFailed'))}
            action={
              <button type="button" onClick={() => refetchLogs()} className="btn-primary">
                {t('common.retry')}
              </button>
            }
          />
        ) : (
          <DataTable
            columns={historyColumns}
            data={logs?.data ?? []}
            total={logs?.total}
            page={historyPage}
            onPageChange={setHistoryPage}
            perPage={HISTORY_PER_PAGE}
            isLoading={logsLoading}
            emptyIcon={<Mail className="w-8 h-8 text-gray-300 dark:text-slate-600" />}
            emptyMessage={t('letters.noEmails')}
          />
        )
      )}

      {/* ── Templates Tab ── */}
      {activeTab === 'templates' && (
        templatesLoading ? (
          <div role="status" aria-label={t('common.loading')} className="grid grid-cols-1 lg:grid-cols-2 xl:grid-cols-3 gap-4">
            {[0, 1, 2].map((i) => (
              <div key={i} className="card p-5 space-y-3">
                <Skeleton className="h-5 w-1/2" />
                <Skeleton className="h-4 w-24" />
                <Skeleton className="h-4 w-full" />
                <Skeleton className="h-4 w-1/3" />
              </div>
            ))}
          </div>
        ) : templatesError ? (
          <div className="card">
            <EmptyState
              icon={AlertTriangle}
              title={t('letters.templatesLoadFailed')}
              description={getErrorMessage(templatesErrorObj, t('letters.templatesLoadFailed'))}
              action={
                <button type="button" onClick={() => refetchTemplates()} className="btn-primary">
                  {t('common.retry')}
                </button>
              }
            />
          </div>
        ) : (
          <div className="grid grid-cols-1 lg:grid-cols-2 xl:grid-cols-3 gap-4">
            {(!templates || templates.length === 0) ? (
              <div className="col-span-full card">
                <EmptyState icon={FileText} title={t('letters.noTemplates')} />
              </div>
            ) : (
              templates.map((tpl) => (
                <div key={tpl.id} className="card p-5 flex flex-col justify-between gap-4">
                  <div className="min-w-0">
                    <div className="flex items-start justify-between gap-2 mb-2">
                      <div className="min-w-0">
                        <h3 className="font-semibold text-gray-900 dark:text-slate-100 truncate">{tpl.name}</h3>
                        <span className="inline-block mt-1 text-xs px-2 py-0.5 rounded-full bg-gray-100 dark:bg-slate-800 text-gray-600 dark:text-slate-300">
                          {t(`letters.types.${tpl.letter_type}`, { defaultValue: tpl.letter_type })}
                        </span>
                      </div>
                      {canManageTemplates && (
                        <div className="flex items-center gap-1 shrink-0">
                          <button
                            type="button"
                            onClick={() => openEditTemplateModal(tpl)}
                            aria-label={t('common.editName', { name: tpl.name })}
                            title={t('common.edit')}
                            className="min-h-11 min-w-11 md:min-h-8 md:min-w-8 flex items-center justify-center rounded-lg text-gray-500 dark:text-slate-400 hover:text-gray-900 dark:hover:text-white hover:bg-gray-100 dark:hover:bg-slate-800 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                          >
                            <Pencil className="w-4 h-4" aria-hidden="true" />
                          </button>
                          <button
                            type="button"
                            disabled={deletingTemplateId === tpl.id && deleteTemplateMutation.isPending}
                            onClick={async () => {
                              const ok = await confirmDialog({
                                description: t('letters.deleteTemplateConfirm', { name: tpl.name }),
                                variant: 'danger',
                              });
                              if (ok) deleteTemplateMutation.mutate(tpl.id);
                            }}
                            aria-label={t('common.deleteName', { name: tpl.name })}
                            title={t('common.delete')}
                            className="min-h-11 min-w-11 md:min-h-8 md:min-w-8 flex items-center justify-center rounded-lg text-gray-500 dark:text-slate-400 hover:text-red-600 dark:hover:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                          >
                            {deletingTemplateId === tpl.id && deleteTemplateMutation.isPending ? (
                              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                            ) : (
                              <Trash2 className="w-4 h-4" aria-hidden="true" />
                            )}
                          </button>
                        </div>
                      )}
                    </div>
                    <p className="text-sm text-gray-600 dark:text-slate-300 mt-2 truncate">{tpl.subject}</p>
                    <p className="text-xs text-gray-500 dark:text-slate-400 mt-1 tabular-nums">{t('letters.updatedAt', { date: formatDate(tpl.updated_at) })}</p>
                  </div>
                  {canPreview && (
                    <button
                      type="button"
                      onClick={() => { void handleLoadTemplate(tpl); }}
                      className="min-h-11 sm:min-h-9 inline-flex items-center text-left text-sm font-medium text-[var(--accent-1)] hover:underline transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] rounded-md"
                    >
                      {t('letters.useTemplate')}
                    </button>
                  )}
                </div>
              ))
            )}
          </div>
        )
      )}

      <LetterPreviewModal
        open={showPreview && preview !== null}
        preview={preview}
        canSendLetters={canSendLetters}
        isSending={sendMutation.isPending}
        sendError={sendMutation.isError ? getErrorMessage(sendMutation.error, t('letters.sendFailed')) : ''}
        sendWarning={
          sendMutation.data && sendMutation.data.status !== 'sent' && sendMutation.data.status !== 'pending'
            ? (sendMutation.data.error_message || t('letters.recordedNotSent'))
            : ''
        }
        onClose={() => setShowPreview(false)}
        onSend={handleSend}
      />

      <LetterTemplateModal
        mode={templateModalMode}
        templateFormId={templateFormId}
        templateName={templateName}
        setTemplateName={setTemplateName}
        templateSubject={templateSubject}
        setTemplateSubject={setTemplateSubject}
        templateBodyHtml={templateBodyHtml}
        setTemplateBodyHtml={setTemplateBodyHtml}
        selectedType={selectedType}
        isSaving={isSavingTemplate}
        error={
          templateFormError ||
          (saveTemplateMutation.isError || updateTemplateMutation.isError
            ? getErrorMessage(saveTemplateMutation.error || updateTemplateMutation.error, t('letters.templateSaveFailed'))
            : '')
        }
        onSubmit={() => {
          setTemplateFormError('');
          const trimmedName = templateName.trim();
          if (!trimmedName) return;
          if (templateModalMode === 'edit' && editingTemplate) {
            const trimmedSubject = templateSubject.trim();
            if (!trimmedSubject || !templateBodyHtml.trim()) {
              setTemplateFormError(t('letters.templateFieldsRequired'));
              return;
            }
            updateTemplateMutation.mutate({
              id: editingTemplate.id,
              name: trimmedName,
              subject: trimmedSubject,
              body_html: templateBodyHtml,
            });
          } else {
            const trimmedSubject = subject.trim();
            if (!trimmedSubject || !bodyHtml.trim()) {
              setTemplateFormError(t('letters.templateFieldsRequired'));
              return;
            }
            saveTemplateMutation.mutate({
              name: trimmedName,
              letter_type: selectedType,
              subject: trimmedSubject,
              body_html: bodyHtml,
            });
          }
        }}
        onClose={() => {
          setTemplateModalMode(null);
          setEditingTemplate(null);
          setTemplateFormError('');
        }}
      />
    </div>
  );
}
