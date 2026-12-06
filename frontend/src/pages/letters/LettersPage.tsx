import { useId, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { keepPreviousData, useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, AtSign, Bold, CheckCircle2, ChevronDown, Clock, Eye, FileText, Italic, Link2, List, Loader2, Mail, Paperclip, Pencil, Plus, RotateCcw, Search, Send, Trash2, Users, X } from 'lucide-react';
import { getEmailTemplates, createEmailTemplate, updateEmailTemplate, deleteEmailTemplate, sendLetter, sendBulkLetters, previewLetter, getEmailLogs, retryEmailLog } from '@/api/email';
import { getEmployee } from '@/api/employees';
import { uploadFile } from '@/api/portal';
import { EmployeePicker } from '@/components/employees/EmployeePicker';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useAuth } from '@/context/AuthContext';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { useConfirm } from '@/lib/confirm';
import { fetchAllEmployees } from '@/lib/employeeFields';
import { SUPER_ADMIN_ROLES, hasAnyRole } from '@/lib/roles';
import { usePermissions } from '@/hooks/usePermissions';
import { localizeCodeLabel, useCodeItems } from '@/hooks/useCodeItems';
import { useToast } from '@/lib/toast';
import { useUnsavedChanges } from '@/hooks/useUnsavedChanges';
import { formatDate, getErrorMessage } from '@/lib/utils';
import type { EmailLog, EmailTemplate, LetterType, PreviewLetterResponse, SendBulkLettersResponse } from '@/types';
import { DEFAULT_TEMPLATES, HISTORY_PER_PAGE, LETTER_TYPE_VALUES, MERGE_VARIABLES, type LetterTab, type RecipientMode } from './letterConfig';
import { StatusBadge } from './LetterStatusBadge';
import { LetterPreviewModal } from './LetterPreviewModal';
import { LetterTemplateModal } from './LetterTemplateModal';

export function LettersPage() {
  const { t, i18n } = useTranslation();
  const { getGroup } = useCodeItems(['LETTER_TYPE']);
  const letterTypeOptions = getGroup('LETTER_TYPE').filter((item) => item.code !== 'welcome');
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
  const effectiveRecipientMode: RecipientMode =
    recipientMode === 'custom'
      ? (canUseCustomEmail ? 'custom' : 'employee')
      : recipientMode === 'bulk'
        ? (canSendLetters && canViewEmployees ? 'bulk' : 'employee')
        : 'employee';
  const [selectedEmployee, setSelectedEmployee] = useState('');
  const [customEmail, setCustomEmail] = useState('');
  const [customName, setCustomName] = useState('');
  const [bulkEmployeeIds, setBulkEmployeeIds] = useState<string[]>([]);
  const [bulkDepartment, setBulkDepartment] = useState('');
  const [bulkResult, setBulkResult] = useState<SendBulkLettersResponse | null>(null);
  const [ccEmails, setCcEmails] = useState('');
  const [bccEmails, setBccEmails] = useState('');
  const [replyTo, setReplyTo] = useState('');
  const [attachmentUrl, setAttachmentUrl] = useState('');
  const [attachmentFilename, setAttachmentFilename] = useState('');
  const [uploadingAttachment, setUploadingAttachment] = useState(false);
  const attachmentInputRef = useRef<HTMLInputElement>(null);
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
  const [historySearch, setHistorySearch] = useState('');
  const [historyStatus, setHistoryStatus] = useState('');
  const [historyLetterType, setHistoryLetterType] = useState('');
  const [historyDateFrom, setHistoryDateFrom] = useState('');
  const [historyDateTo, setHistoryDateTo] = useState('');
  const [retryingLogId, setRetryingLogId] = useState<string | null>(null);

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

  const { data: bulkEmployees = [], isLoading: bulkEmployeesLoading } = useQuery({
    queryKey: ['employees', 'bulk-letters'],
    queryFn: () => fetchAllEmployees({ is_active: true }),
    enabled: effectiveRecipientMode === 'bulk' && canViewEmployees,
  });
  const bulkDepartments = useMemo(() => {
    const depts = new Set<string>();
    for (const emp of bulkEmployees) {
      if (emp.department && emp.department.trim()) depts.add(emp.department.trim());
    }
    return Array.from(depts).sort();
  }, [bulkEmployees]);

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
    queryKey: ['emailLogs', historyPage, historySearch, historyStatus, historyLetterType, historyDateFrom, historyDateTo],
    queryFn: () =>
      getEmailLogs({
        page: historyPage,
        per_page: HISTORY_PER_PAGE,
        search: historySearch.trim() || undefined,
        status: historyStatus || undefined,
        letter_type: historyLetterType || undefined,
        date_from: historyDateFrom || undefined,
        date_to: historyDateTo || undefined,
      }),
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
      setCcEmails('');
      setBccEmails('');
      setReplyTo('');
      setAttachmentUrl('');
      setAttachmentFilename('');
      setSeedBaseline({ subject, body: bodyHtml });
    },
  });

  const bulkSendMutation = useMutation({
    mutationFn: sendBulkLetters,
    onSettled: () => {
      queryClient.invalidateQueries({ queryKey: ['emailLogs'] });
    },
    onSuccess: (res) => {
      setBulkResult(res);
      toast.success(t('letters.bulkSentToast', { queued: res.queued, skipped: res.skipped }));
      setBulkEmployeeIds([]);
    },
    onError: (err) => toast.error(getErrorMessage(err, t('letters.sendFailed'))),
  });

  const retryMutation = useMutation({
    mutationFn: retryEmailLog,
    onMutate: (id) => setRetryingLogId(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['emailLogs'] });
      toast.success(t('letters.retryQueued'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('letters.sendFailed'))),
    onSettled: () => setRetryingLogId(null),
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
    const template = DEFAULT_TEMPLATES[type] ?? DEFAULT_TEMPLATES.general;
    const nextSubject = template.subject;
    const nextBody = template.body;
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

  const applyFormatTag = (kind: 'bold' | 'italic' | 'list' | 'link') => {
    const el = bodyTextareaRef.current;
    const start = el?.selectionStart ?? bodyHtml.length;
    const end = el?.selectionEnd ?? bodyHtml.length;
    const selected = bodyHtml.slice(start, end);
    let snippet = '';
    if (kind === 'bold') {
      snippet = `<strong>${selected || t('letters.formatSampleText')}</strong>`;
    } else if (kind === 'italic') {
      snippet = `<em>${selected || t('letters.formatSampleText')}</em>`;
    } else if (kind === 'list') {
      const inner = selected || t('letters.formatSampleText');
      snippet = `<ul>\n  <li>${inner}</li>\n</ul>`;
    } else {
      // i18n-ok: HTML link template URL
      snippet = `<a href="https://">${selected || t('letters.formatLinkText')}</a>`;
    }
    const next = bodyHtml.slice(0, start) + snippet + bodyHtml.slice(end);
    setBodyHtml(next);
    window.requestAnimationFrame(() => {
      if (!el) return;
      el.focus();
      const pos = start + snippet.length;
      el.setSelectionRange(pos, pos);
    });
  };

  const handleAttachmentSelect = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    setUploadingAttachment(true);
    try {
      const uploaded = await uploadFile(file);
      setAttachmentUrl(uploaded.url);
      setAttachmentFilename(uploaded.file_name || file.name);
    } catch (err) {
      toast.error(getErrorMessage(err, t('common.error')));
    } finally {
      setUploadingAttachment(false);
      if (attachmentInputRef.current) attachmentInputRef.current.value = '';
    }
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
      : effectiveRecipientMode === 'custom'
        ? canUseCustomEmail && /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(trimmedCustomEmail)
        : canSendLetters && canViewEmployees && bulkEmployeeIds.length > 0;

  const canSend = canSendLetters && hasValidRecipient && subject.trim().length > 0 && bodyHtml.trim().length > 0;
  const canSubmitPreview =
    canPreview &&
    effectiveRecipientMode !== 'bulk' &&
    hasValidRecipient &&
    subject.trim().length > 0 &&
    bodyHtml.trim().length > 0;

  const optionalEmailFields = {
    cc_emails: ccEmails.trim() || undefined,
    bcc_emails: bccEmails.trim() || undefined,
    reply_to: replyTo.trim() || undefined,
    attachment_url: attachmentUrl || undefined,
    attachment_filename: attachmentFilename || undefined,
  };

  const handlePreview = () => {
    if (!hasValidRecipient || effectiveRecipientMode === 'bulk' || !subject.trim() || !bodyHtml.trim() || !canPreview) return;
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
    if (!canSend || effectiveRecipientMode === 'bulk') return;
    if (effectiveRecipientMode === 'employee') {
      sendMutation.mutate({
        employee_id: selectedEmployee,
        letter_type: selectedType,
        subject: subject.trim(),
        body_html: bodyHtml,
        template_id: loadedTemplateId,
        ...optionalEmailFields,
      });
    } else {
      sendMutation.mutate({
        recipient_email: trimmedCustomEmail,
        recipient_name: customName.trim() || undefined,
        letter_type: selectedType,
        subject: subject.trim(),
        body_html: bodyHtml,
        template_id: loadedTemplateId,
        ...optionalEmailFields,
      });
    }
  };

  const handleBulkSend = async () => {
    if (!canSend || effectiveRecipientMode !== 'bulk') return;
    const ok = await confirmDialog({
      title: t('letters.bulkConfirmTitle'),
      description: t('letters.bulkConfirmDescription', { count: bulkEmployeeIds.length }),
      confirmLabel: t('letters.sendBulk'),
    });
    if (!ok) return;
    setBulkResult(null);
    bulkSendMutation.mutate({
      employee_ids: bulkEmployeeIds,
      letter_type: selectedType,
      subject: subject.trim(),
      body_html: bodyHtml,
      template_id: loadedTemplateId,
      ...optionalEmailFields,
    });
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
        <div className="space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            <StatusBadge status={log.status} />
            {canSendLetters && log.status === 'failed' && (
              <button
                type="button"
                disabled={retryingLogId === log.id && retryMutation.isPending}
                onClick={() => retryMutation.mutate(log.id)}
                className="min-h-11 sm:min-h-7 px-2 py-0.5 text-xs font-medium rounded-md border border-gray-200 dark:border-slate-700 text-gray-700 dark:text-slate-200 hover:bg-gray-50 dark:hover:bg-slate-800 inline-flex items-center gap-1 disabled:opacity-50"
              >
                <RotateCcw className="w-3 h-3" aria-hidden="true" />
                {t('common.retry')}
              </button>
            )}
          </div>
          {log.attachment_filename && (
            <p className="text-[11px] text-gray-500 dark:text-slate-400 inline-flex items-center gap-1">
              <Paperclip className="w-3 h-3" aria-hidden="true" /> {log.attachment_filename}
            </p>
          )}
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
                {letterTypeOptions.map((lt) => {
                  const code = lt.code as LetterType;
                  return (
                    <button
                      type="button"
                      key={lt.id}
                      aria-pressed={selectedType === code}
                      onClick={() => { void handleTypeChange(code); }}
                      className={`min-h-11 text-left p-2.5 sm:p-3 rounded-xl border-2 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                        selectedType === code
                          ? 'border-[var(--accent-1)] bg-[var(--accent-soft)]'
                          : 'border-gray-100 dark:border-slate-800 hover:border-gray-200 dark:hover:border-slate-700'
                      }`}
                    >
                      <p className="text-sm font-medium text-gray-900 dark:text-slate-100">
                        {t(`letters.types.${lt.code}`, {
                          defaultValue: localizeCodeLabel(lt, i18n.language),
                        })}
                      </p>
                      <p className="text-xs text-gray-500 dark:text-slate-400 mt-0.5 line-clamp-2">
                        {t(`letters.types.${lt.code}Description`, { defaultValue: '' })}
                      </p>
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Recipient */}
            <div className="card p-5 sm:p-6">
              <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
                <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100">{t('letters.recipient')}</h2>
                {(canUseCustomEmail || (canSendLetters && canViewEmployees)) && (
                  <div className="flex flex-wrap gap-1 bg-gray-100 dark:bg-slate-800 p-0.5 rounded-lg">
                    <button
                      type="button"
                      aria-pressed={effectiveRecipientMode === 'employee'}
                      onClick={() => { setRecipientMode('employee'); setBulkResult(null); }}
                      className={`min-h-11 sm:min-h-9 flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                        effectiveRecipientMode === 'employee'
                          ? 'bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 shadow-sm'
                          : 'text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-slate-200'
                      }`}
                    >
                      <Users className="w-3.5 h-3.5" aria-hidden="true" />
                      {t('common.employee')}
                    </button>
                    {canUseCustomEmail && (
                      <button
                        type="button"
                        aria-pressed={effectiveRecipientMode === 'custom'}
                        onClick={() => { setRecipientMode('custom'); setBulkResult(null); }}
                        className={`min-h-11 sm:min-h-9 flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                          effectiveRecipientMode === 'custom'
                            ? 'bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 shadow-sm'
                            : 'text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-slate-200'
                        }`}
                      >
                        <AtSign className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('letters.customEmail')}
                      </button>
                    )}
                    {canSendLetters && canViewEmployees && (
                      <button
                        type="button"
                        aria-pressed={effectiveRecipientMode === 'bulk'}
                        onClick={() => setRecipientMode('bulk')}
                        className={`min-h-11 sm:min-h-9 flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                          effectiveRecipientMode === 'bulk'
                            ? 'bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 shadow-sm'
                            : 'text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-slate-200'
                        }`}
                      >
                        <Users className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('letters.bulkMode')}
                      </button>
                    )}
                  </div>
                )}
              </div>

              {effectiveRecipientMode === 'bulk' ? (
                <div className="space-y-3">
                  <div className="flex flex-wrap items-end gap-2">
                    <div className="flex-1 min-w-[180px]">
                      <label htmlFor="bulk-dept-select" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
                        {t('letters.selectDepartment')}
                      </label>
                      <select
                        id="bulk-dept-select"
                        value={bulkDepartment}
                        onChange={(e) => {
                          const dept = e.target.value;
                          setBulkDepartment(dept);
                          if (dept) {
                            const matching = bulkEmployees
                              .filter((emp) => emp.department === dept && emp.email)
                              .map((emp) => emp.id);
                            setBulkEmployeeIds(matching);
                          }
                        }}
                        className="form-input min-h-11 sm:min-h-9 text-sm"
                      >
                        <option value="">{t('letters.allDepartments')}</option>
                        {bulkDepartments.map((d) => (
                          <option key={d} value={d}>{d}</option>
                        ))}
                      </select>
                    </div>
                    <button
                      type="button"
                      onClick={() =>
                        setBulkEmployeeIds(bulkEmployees.filter((e) => e.email).map((e) => e.id))
                      }
                      className="btn-secondary min-h-11 sm:min-h-9 text-xs"
                    >
                      {t('common.selectAll')}
                    </button>
                    <button
                      type="button"
                      onClick={() => { setBulkDepartment(''); setBulkEmployeeIds([]); }}
                      className="btn-secondary min-h-11 sm:min-h-9 text-xs"
                    >
                      {t('common.clear')}
                    </button>
                  </div>

                  {bulkEmployeesLoading ? (
                    <p className="text-xs text-gray-500 dark:text-slate-400">{t('common.loading')}</p>
                  ) : (
                    <div className="max-h-48 overflow-y-auto border border-gray-200 dark:border-slate-800 rounded-xl divide-y divide-gray-100 dark:divide-slate-800">
                      {bulkEmployees.map((emp) => {
                        const checked = bulkEmployeeIds.includes(emp.id);
                        return (
                          <label
                            key={emp.id}
                            className="flex items-center justify-between gap-2 px-3 py-2 text-xs hover:bg-gray-50 dark:hover:bg-slate-800/40 cursor-pointer"
                          >
                            <span className="flex items-center gap-2 min-w-0">
                              <input
                                type="checkbox"
                                checked={checked}
                                disabled={!emp.email}
                                onChange={(e) => {
                                  if (e.target.checked) {
                                    setBulkEmployeeIds((prev) => Array.from(new Set([...prev, emp.id])));
                                  } else {
                                    setBulkEmployeeIds((prev) => prev.filter((id) => id !== emp.id));
                                  }
                                }}
                                className="h-4 w-4 rounded border-gray-300 text-[var(--accent-1)] focus:ring-[var(--ring)]"
                              />
                              <span className="font-medium text-gray-900 dark:text-slate-100 truncate">
                                {emp.full_name}
                              </span>
                            </span>
                            <span className="text-gray-500 dark:text-slate-400 truncate">
                              {emp.email || t('letters.noEmailOnFile')}
                            </span>
                          </label>
                        );
                      })}
                    </div>
                  )}
                  <p className="text-xs text-gray-600 dark:text-slate-300">
                    {t('letters.selectedRecipientsCount', { count: bulkEmployeeIds.length })}
                  </p>
                  {bulkResult && (
                    <div className="p-3 rounded-xl bg-emerald-50 dark:bg-emerald-500/10 border border-emerald-200 dark:border-emerald-500/25 text-xs text-emerald-800 dark:text-emerald-300 space-y-1">
                      <p className="font-medium flex items-center gap-1.5">
                        <CheckCircle2 className="w-4 h-4 shrink-0" aria-hidden="true" />
                        {t('letters.bulkResultSummary', { queued: bulkResult.queued, skipped: bulkResult.skipped })}
                      </p>
                      {bulkResult.errors.length > 0 && (
                        <ul className="list-disc list-inside text-amber-700 dark:text-amber-300">
                          {bulkResult.errors.map((errItem) => (
                            <li key={errItem.employee_id}>{errItem.employee_id.slice(0, 8)}: {errItem.error}</li>
                          ))}
                        </ul>
                      )}
                    </div>
                  )}
                </div>
              ) : effectiveRecipientMode === 'employee' ? (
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
                  <div className="space-y-2">
                    <div className="flex flex-wrap items-center gap-1 border border-gray-200 dark:border-slate-700 rounded-lg p-1 bg-gray-50 dark:bg-slate-800/50">
                      <button
                        type="button"
                        onClick={() => applyFormatTag('bold')}
                        aria-label={t('letters.formatBold')}
                        title={t('letters.formatBold')}
                        className="min-h-9 px-2 py-1 rounded text-xs font-medium text-gray-700 dark:text-slate-200 hover:bg-white dark:hover:bg-slate-700 inline-flex items-center gap-1"
                      >
                        <Bold className="w-3.5 h-3.5" aria-hidden="true" /> {t('letters.formatBold')}
                      </button>
                      <button
                        type="button"
                        onClick={() => applyFormatTag('italic')}
                        aria-label={t('letters.formatItalic')}
                        title={t('letters.formatItalic')}
                        className="min-h-9 px-2 py-1 rounded text-xs font-medium text-gray-700 dark:text-slate-200 hover:bg-white dark:hover:bg-slate-700 inline-flex items-center gap-1"
                      >
                        <Italic className="w-3.5 h-3.5" aria-hidden="true" /> {t('letters.formatItalic')}
                      </button>
                      <button
                        type="button"
                        onClick={() => applyFormatTag('list')}
                        aria-label={t('letters.formatList')}
                        title={t('letters.formatList')}
                        className="min-h-9 px-2 py-1 rounded text-xs font-medium text-gray-700 dark:text-slate-200 hover:bg-white dark:hover:bg-slate-700 inline-flex items-center gap-1"
                      >
                        <List className="w-3.5 h-3.5" aria-hidden="true" /> {t('letters.formatList')}
                      </button>
                      <button
                        type="button"
                        onClick={() => applyFormatTag('link')}
                        aria-label={t('letters.formatLink')}
                        title={t('letters.formatLink')}
                        className="min-h-9 px-2 py-1 rounded text-xs font-medium text-gray-700 dark:text-slate-200 hover:bg-white dark:hover:bg-slate-700 inline-flex items-center gap-1"
                      >
                        <Link2 className="w-3.5 h-3.5" aria-hidden="true" /> {t('letters.formatLink')}
                      </button>
                    </div>
                    <textarea
                      {...aria}
                      ref={bodyTextareaRef}
                      value={bodyHtml}
                      onChange={(e) => setBodyHtml(e.target.value)}
                      rows={12}
                      className="form-input font-mono sm:text-sm"
                    />
                  </div>
                )}
              </FormField>

              {/* CC / BCC / Reply-To & Attachment */}
              <details className="rounded-xl border border-gray-200 dark:border-slate-800 p-3 bg-gray-50/50 dark:bg-slate-900/40">
                <summary className="text-xs font-medium text-gray-700 dark:text-slate-300 cursor-pointer select-none">
                  {t('letters.deliveryOptions')}
                </summary>
                <div className="mt-3 grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <FormField label={t('letters.ccEmails')}>
                    {(aria) => (
                      <input
                        {...aria}
                        type="text"
                        value={ccEmails}
                        onChange={(e) => setCcEmails(e.target.value)}
                        // i18n-ok: comma-separated email format example
                        placeholder="hr@example.com, payroll@example.com"
                        className="form-input text-sm"
                      />
                    )}
                  </FormField>
                  <FormField label={t('letters.bccEmails')}>
                    {(aria) => (
                      <input
                        {...aria}
                        type="text"
                        value={bccEmails}
                        onChange={(e) => setBccEmails(e.target.value)}
                        // i18n-ok: email format example
                        placeholder="archive@example.com"
                        className="form-input text-sm"
                      />
                    )}
                  </FormField>
                  <FormField label={t('letters.replyTo')}>
                    {(aria) => (
                      <input
                        {...aria}
                        type="email"
                        value={replyTo}
                        onChange={(e) => setReplyTo(e.target.value)}
                        // i18n-ok: email format example
                        placeholder="reply@example.com"
                        className="form-input text-sm"
                      />
                    )}
                  </FormField>
                  <div>
                    <label className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
                      {t('letters.attachment')}
                    </label>
                    <div className="flex flex-wrap items-center gap-2">
                      <label className="btn-secondary min-h-11 sm:min-h-9 text-xs cursor-pointer">
                        <Paperclip className="w-3.5 h-3.5" aria-hidden="true" />
                        {uploadingAttachment ? t('common.loading') : t('letters.attachFile')}
                        <input
                          ref={attachmentInputRef}
                          type="file"
                          onChange={(e) => { void handleAttachmentSelect(e); }}
                          className="sr-only"
                        />
                      </label>
                      {attachmentFilename && (
                        <span className="inline-flex items-center gap-1.5 text-xs text-gray-700 dark:text-slate-200 bg-white dark:bg-slate-800 border border-gray-200 dark:border-slate-700 px-2.5 py-1 rounded-lg">
                          <span className="truncate max-w-[160px]">{attachmentFilename}</span>
                          <button
                            type="button"
                            onClick={() => { setAttachmentUrl(''); setAttachmentFilename(''); }}
                            aria-label={t('common.removeFile')}
                            className="text-gray-400 hover:text-gray-700 dark:hover:text-white"
                          >
                            <X className="w-3.5 h-3.5" aria-hidden="true" />
                          </button>
                        </span>
                      )}
                    </div>
                  </div>
                </div>
              </details>

              {previewMutation.isError && (
                <div role="alert" className="bg-red-50 dark:bg-red-500/10 text-red-600 dark:text-red-300 text-sm px-4 py-3 rounded-lg border border-red-200 dark:border-red-500/30">
                  {getErrorMessage(previewMutation.error, t('letters.previewFailed'))}
                </div>
              )}

              {/* Action buttons */}
              <div className="flex flex-wrap gap-3">
                {effectiveRecipientMode === 'bulk' ? (
                  <button
                    type="button"
                    onClick={() => { void handleBulkSend(); }}
                    disabled={!canSend || bulkSendMutation.isPending}
                    className="btn-primary w-full sm:w-auto"
                  >
                    {bulkSendMutation.isPending ? (
                      <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                    ) : (
                      <Send className="w-4 h-4" aria-hidden="true" />
                    )}
                    {bulkSendMutation.isPending ? t('common.sending') : t('letters.sendBulk')}
                  </button>
                ) : (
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
                )}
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
        <div className="space-y-4">
          <div className="card p-4 grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-3">
            <div>
              <label htmlFor="letters-history-search" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
                {t('common.search')}
              </label>
              <div className="relative">
                <Search className="w-3.5 h-3.5 text-gray-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" aria-hidden="true" />
                <input
                  id="letters-history-search"
                  type="search"
                  value={historySearch}
                  onChange={(e) => { setHistorySearch(e.target.value); setHistoryPage(1); }}
                  placeholder={t('letters.historySearchPlaceholder')}
                  className="form-input pl-8 min-h-11 sm:min-h-9"
                />
              </div>
            </div>
            <div>
              <label htmlFor="letters-history-status" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
                {t('common.status')}
              </label>
              <select
                id="letters-history-status"
                value={historyStatus}
                onChange={(e) => { setHistoryStatus(e.target.value); setHistoryPage(1); }}
                className="form-input min-h-11 sm:min-h-9"
              >
                <option value="">{t('common.all')}</option>
                <option value="sent">{t('letters.status.sent')}</option>
                <option value="pending">{t('letters.status.pending')}</option>
                <option value="failed">{t('letters.status.failed')}</option>
              </select>
            </div>
            <div>
              <label htmlFor="letters-history-type" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
                {t('letters.type')}
              </label>
              <select
                id="letters-history-type"
                value={historyLetterType}
                onChange={(e) => { setHistoryLetterType(e.target.value); setHistoryPage(1); }}
                className="form-input min-h-11 sm:min-h-9"
              >
                <option value="">{t('common.all')}</option>
                {[...LETTER_TYPE_VALUES, 'welcome'].map((lt) => (
                  <option key={lt} value={lt}>{t(`letters.types.${lt}`, { defaultValue: lt })}</option>
                ))}
              </select>
            </div>
            <div>
              <label htmlFor="letters-history-from" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
                {t('common.from')}
              </label>
              <input
                id="letters-history-from"
                type="date"
                value={historyDateFrom}
                onChange={(e) => { setHistoryDateFrom(e.target.value); setHistoryPage(1); }}
                className="form-input min-h-11 sm:min-h-9"
              />
            </div>
            <div>
              <label htmlFor="letters-history-to" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
                {t('common.to')}
              </label>
              <input
                id="letters-history-to"
                type="date"
                value={historyDateTo}
                onChange={(e) => { setHistoryDateTo(e.target.value); setHistoryPage(1); }}
                className="form-input min-h-11 sm:min-h-9"
              />
            </div>
          </div>

          {logsError ? (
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
          )}
        </div>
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
