import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { FileEdit, Loader2, Send, Trash2 } from 'lucide-react';
import type { EmployeeChangeRequestType } from '@/api/approvals';
import {
  cancelMyProfileChangeRequest,
  createMyProfileChangeRequest,
  listMyProfileChangeRequests,
} from '@/api/portal';
import { FormField } from '@/components/ui/FormField';
import { formatDate } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { getErrorMessage, parseRmToSen } from '@/lib/utils';
import { RequestStatusBadge } from '@/pages/approvals/ApprovalShared';
import type { Employee } from '@/types';

export function ProfileChangeRequestsCard({ profile }: { profile: Employee }) {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();

  const [requestType, setRequestType] = useState<EmployeeChangeRequestType>('bank_account');
  const [reason, setReason] = useState('');
  const [validationError, setValidationError] = useState('');

  // Bank fields
  const [bankName, setBankName] = useState(profile.bank_name ?? '');
  const [bankAccountNumber, setBankAccountNumber] = useState(profile.bank_account_number ?? '');
  const [bankAccountType, setBankAccountType] = useState(profile.bank_account_type ?? 'savings');

  // Contact fields
  const [phone, setPhone] = useState(profile.phone ?? '');
  const [email, setEmail] = useState(profile.email ?? '');
  const [addressLine1, setAddressLine1] = useState(profile.address_line1 ?? '');
  const [addressLine2, setAddressLine2] = useState(profile.address_line2 ?? '');
  const [city, setCity] = useState(profile.city ?? '');
  const [stateName, setStateName] = useState(profile.state ?? '');
  const [postcode, setPostcode] = useState(profile.postcode ?? '');

  // Tax relief fields
  const [maritalStatus, setMaritalStatus] = useState(profile.marital_status ?? 'single');
  const [workingSpouse, setWorkingSpouse] = useState(Boolean(profile.working_spouse));
  const [numChildren, setNumChildren] = useState(String(profile.num_children ?? 0));
  const [zakatEligible, setZakatEligible] = useState(Boolean(profile.zakat_eligible));
  const [zakatMonthlyRm, setZakatMonthlyRm] = useState(
    profile.zakat_monthly_amount ? (profile.zakat_monthly_amount / 100).toFixed(2) : '',
  );
  const [ptptnMonthlyRm, setPtptnMonthlyRm] = useState(
    profile.ptptn_monthly_amount ? (profile.ptptn_monthly_amount / 100).toFixed(2) : '',
  );

  const requestsQuery = useQuery({
    queryKey: ['my-profile-change-requests'],
    queryFn: listMyProfileChangeRequests,
  });

  const submitM = useMutation({
    mutationFn: createMyProfileChangeRequest,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['my-profile-change-requests'] });
      setReason('');
      setValidationError('');
      toast.success(t('portal.profile.changeRequestSubmitted'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const cancelM = useMutation({
    mutationFn: cancelMyProfileChangeRequest,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['my-profile-change-requests'] });
      toast.success(t('portal.profile.changeRequestCancelled'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    setValidationError('');
    const payload: Record<string, unknown> = {};

    if (requestType === 'bank_account') {
      if (bankName.trim()) payload.bank_name = bankName.trim();
      if (bankAccountNumber.trim()) payload.bank_account_number = bankAccountNumber.trim();
      if (bankAccountType === 'savings' || bankAccountType === 'current') {
        payload.bank_account_type = bankAccountType;
      }
    } else if (requestType === 'contact_details') {
      if (phone.trim()) payload.phone = phone.trim();
      if (email.trim()) payload.email = email.trim();
      if (addressLine1.trim()) payload.address_line1 = addressLine1.trim();
      if (addressLine2.trim()) payload.address_line2 = addressLine2.trim();
      if (city.trim()) payload.city = city.trim();
      if (stateName.trim()) payload.state = stateName.trim();
      if (postcode.trim()) payload.postcode = postcode.trim();
    } else {
      if (maritalStatus) payload.marital_status = maritalStatus;
      payload.working_spouse = workingSpouse;
      const childrenNum = Number.parseInt(numChildren || '0', 10);
      if (Number.isFinite(childrenNum) && childrenNum >= 0) payload.num_children = childrenNum;
      payload.zakat_eligible = zakatEligible;
      if (zakatMonthlyRm.trim()) {
        const valSen = parseRmToSen(zakatMonthlyRm);
        if (valSen !== null) payload.zakat_monthly_amount = valSen;
      }
      if (ptptnMonthlyRm.trim()) {
        const valSen = parseRmToSen(ptptnMonthlyRm);
        if (valSen !== null) payload.ptptn_monthly_amount = valSen;
      }
    }

    if (Object.keys(payload).length === 0) {
      setValidationError(t('portal.profile.changeRequestEmptyError'));
      return;
    }

    submitM.mutate({
      request_type: requestType,
      payload,
      reason: reason.trim() || undefined,
    });
  };

  const requests = requestsQuery.data ?? [];

  return (
    <section className="card space-y-5" aria-labelledby="profile-change-requests-heading">
      <div className="flex items-center gap-2">
        <FileEdit className="w-4 h-4 text-[var(--accent-1)]" aria-hidden="true" />
        <div>
          <h2 id="profile-change-requests-heading" className="text-base font-semibold text-[var(--foreground)]">
            {t('portal.profile.changeRequestTitle')}
          </h2>
          <p className="text-xs text-[var(--muted-foreground)]">
            {t('portal.profile.changeRequestSubtitle')}
          </p>
        </div>
      </div>

      <form onSubmit={handleSubmit} className="space-y-4">
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <FormField label={t('common.type')}>
            {(aria) => (
              <select
                {...aria}
                value={requestType}
                onChange={(e) => setRequestType(e.target.value as EmployeeChangeRequestType)}
                className="form-input"
              >
                <option value="bank_account">{t('approvals.profileChanges.types.bank_account')}</option>
                <option value="contact_details">{t('approvals.profileChanges.types.contact_details')}</option>
                <option value="tax_relief">{t('approvals.profileChanges.types.tax_relief')}</option>
              </select>
            )}
          </FormField>

          <FormField label={t('common.reason')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                maxLength={500}
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                placeholder={t('portal.profile.changeRequestReasonPlaceholder')}
                className="form-input"
              />
            )}
          </FormField>
        </div>

        {requestType === 'bank_account' && (
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <FormField label={t('employees.form.bankName')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={bankName}
                  onChange={(e) => setBankName(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.form.accountNumber')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={bankAccountNumber}
                  onChange={(e) => setBankAccountNumber(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.bankAccountType')}>
              {(aria) => (
                <select
                  {...aria}
                  value={bankAccountType}
                  onChange={(e) => setBankAccountType(e.target.value)}
                  className="form-input"
                >
                  <option value="savings">{t('enums.bankAccountType.savings')}</option>
                  <option value="current">{t('enums.bankAccountType.current')}</option>
                </select>
              )}
            </FormField>
          </div>
        )}

        {requestType === 'contact_details' && (
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
            <FormField label={t('employees.fields.phone')}>
              {(aria) => (
                <input
                  {...aria}
                  type="tel"
                  value={phone}
                  onChange={(e) => setPhone(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.email')}>
              {(aria) => (
                <input
                  {...aria}
                  type="email"
                  value={email}
                  onChange={(e) => setEmail(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.form.postcode')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={postcode}
                  onChange={(e) => setPostcode(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={t('employees.form.addressLine1')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={addressLine1}
                  onChange={(e) => setAddressLine1(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.form.addressLine2')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={addressLine2}
                  onChange={(e) => setAddressLine2(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.form.city')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={city}
                  onChange={(e) => setCity(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.form.state')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={stateName}
                  onChange={(e) => setStateName(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
          </div>
        )}

        {requestType === 'tax_relief' && (
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3 items-end">
            <FormField label={t('employees.fields.maritalStatus')}>
              {(aria) => (
                <select
                  {...aria}
                  value={maritalStatus}
                  onChange={(e) => setMaritalStatus(e.target.value)}
                  className="form-input"
                >
                  <option value="single">{t('enums.maritalStatus.single')}</option>
                  <option value="married">{t('enums.maritalStatus.married')}</option>
                  <option value="divorced">{t('enums.maritalStatus.divorced')}</option>
                  <option value="widowed">{t('enums.maritalStatus.widowed')}</option>
                </select>
              )}
            </FormField>
            <FormField label={t('employees.fields.children')}>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  min="0"
                  max="30"
                  value={numChildren}
                  onChange={(e) => setNumChildren(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.zakatMonthly')}>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  min="0"
                  step="0.01"
                  value={zakatMonthlyRm}
                  onChange={(e) => setZakatMonthlyRm(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={t('employees.fields.ptptnMonthly')}>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  min="0"
                  step="0.01"
                  value={ptptnMonthlyRm}
                  onChange={(e) => setPtptnMonthlyRm(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <label className="flex items-center gap-2 text-xs text-[var(--foreground)] cursor-pointer py-1">
              <input
                type="checkbox"
                checked={workingSpouse}
                onChange={(e) => setWorkingSpouse(e.target.checked)}
                className="h-4 w-4 rounded border-gray-300 text-[var(--accent-1)]"
              />
              {t('employees.fields.workingSpouse')}
            </label>
            <label className="flex items-center gap-2 text-xs text-[var(--foreground)] cursor-pointer py-1">
              <input
                type="checkbox"
                checked={zakatEligible}
                onChange={(e) => setZakatEligible(e.target.checked)}
                className="h-4 w-4 rounded border-gray-300 text-[var(--accent-1)]"
              />
              {t('employees.form.zakatEligible')}
            </label>
          </div>
        )}

        {validationError && (
          <p className="text-xs text-red-600 dark:text-red-400" role="alert">
            {validationError}
          </p>
        )}

        <div className="flex justify-end">
          <button type="submit" disabled={submitM.isPending} className="btn-primary text-xs">
            {submitM.isPending ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
            ) : (
              <Send className="w-3.5 h-3.5" aria-hidden="true" />
            )}
            {t('portal.profile.submitChangeRequest')}
          </button>
        </div>
      </form>

      {requests.length > 0 && (
        <div className="space-y-2 pt-3 border-t border-[var(--border)]">
          <h3 className="text-xs font-semibold uppercase tracking-wider text-[var(--muted-foreground)]">
            {t('portal.profile.recentChangeRequests')}
          </h3>
          <div className="divide-y divide-[var(--border)]">
            {requests.map((r) => (
              <div key={r.id} className="py-2.5 flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2 text-xs">
                <div className="space-y-0.5 min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-medium text-[var(--foreground)]">
                      {t(`approvals.profileChanges.types.${r.request_type}`, {
                        defaultValue: r.request_type,
                      })}
                    </span>
                    <RequestStatusBadge status={r.status} />
                    <span className="text-[var(--muted-foreground)] tabular-nums">
                      {formatDate(r.created_at)}
                    </span>
                  </div>
                  {r.review_notes && (
                    <p className="text-[var(--muted-foreground)]">{r.review_notes}</p>
                  )}
                </div>
                {r.status === 'pending' && (
                  <button
                    type="button"
                    disabled={cancelM.isPending}
                    onClick={() => cancelM.mutate(r.id)}
                    className="inline-flex items-center gap-1 text-red-600 dark:text-red-400 hover:underline self-start sm:self-center shrink-0"
                  >
                    <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                    {t('common.cancel')}
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </section>
  );
}
