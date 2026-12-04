import { useState } from 'react';
import { Check, ChevronDown, XCircle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useMediaQuery } from '@/hooks/useMediaQuery';

const STAGES = [
  { key: 'draft', labelKey: 'ux.payrollStepper.draft' },
  { key: 'processed', labelKey: 'ux.payrollStepper.processed' },
  { key: 'pending_approval', labelKey: 'ux.payrollStepper.pendingApproval' },
  { key: 'approved', labelKey: 'ux.payrollStepper.approved' },
  { key: 'paid', labelKey: 'ux.payrollStepper.paid' },
] as const;

function resolveStageIndex(status: string): number {
  switch (status) {
    case 'draft':
      return 0;
    case 'processing':
    case 'processed':
      return 1;
    case 'pending_approval':
      return 2;
    case 'approved':
      return 3;
    case 'paid':
      return 4;
    default:
      return -1;
  }
}

export function PayrollLifecycleStepper({ status }: { status: string }) {
  const { t } = useTranslation();
  const isSmUp = useMediaQuery('(min-width: 640px)', true);
  const [expanded, setExpanded] = useState(false);

  if (status === 'cancelled') {
    return (
      <div
        className="card mb-6 !py-3.5 !px-4 flex items-center gap-2.5 !border-red-200/80 dark:!border-red-900/50 !bg-red-50/70 dark:!bg-red-950/30"
        role="status"
      >
        <XCircle className="h-5 w-5 shrink-0 text-red-600 dark:text-red-400" aria-hidden="true" />
        <span className="text-sm font-semibold text-red-700 dark:text-red-300">
          {t('ux.payrollStepper.cancelled')}
        </span>
      </div>
    );
  }

  const activeIndex = resolveStageIndex(status);
  if (activeIndex < 0) return null;
  const activeStage = STAGES[activeIndex];
  const progressPct = Math.round(((activeIndex + 1) / STAGES.length) * 100);

  return (
    <section className="card mb-6 !py-3 !px-4 sm:!py-3.5" aria-label={t('ux.payrollStepper.navLabel')}>
      {!isSmUp && (
        <div>
          <button
            type="button"
            onClick={() => setExpanded((prev) => !prev)}
            aria-expanded={expanded}
            className="min-h-11 w-full flex items-center justify-between gap-3 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] rounded-lg"
          >
            <div className="flex items-center gap-2.5 min-w-0">
              <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-xs font-bold tabular-nums bg-[var(--accent-1)] text-[var(--accent-fg)]">
                {activeIndex + 1}/{STAGES.length}
              </span>
              <span className="text-sm font-semibold text-gray-900 dark:text-slate-100 truncate">
                {t(activeStage.labelKey)}
              </span>
            </div>
            <ChevronDown
              className={`h-4 w-4 shrink-0 text-[var(--muted-foreground)] transition-transform ${expanded ? 'rotate-180' : ''}`}
              aria-hidden="true"
            />
          </button>
          <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-[var(--surface-subtle)]">
            <div
              className="h-full rounded-full bg-[var(--accent-1)] transition-all"
              style={{ width: `${progressPct}%` }}
            />
          </div>
        </div>
      )}

      {(isSmUp || expanded) && (
        <ol className={`grid grid-cols-1 gap-2.5 sm:grid-cols-3 lg:grid-cols-5 ${!isSmUp ? 'mt-3 pt-3 border-t border-[var(--border)]' : ''}`}>
          {STAGES.map((stage, idx) => {
            const completed = idx < activeIndex;
            const current = idx === activeIndex;
            return (
              <li
                key={stage.key}
                className="flex items-center gap-2.5 min-w-0"
                aria-current={current ? 'step' : undefined}
              >
                <span
                  className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-xs font-bold tabular-nums transition-all ${
                    completed
                      ? 'bg-emerald-500 text-white shadow-xs'
                      : current
                        ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                        : 'bg-[var(--surface-subtle)] text-[var(--muted-foreground)] border border-[var(--border)]'
                  }`}
                  aria-hidden="true"
                >
                  {completed ? <Check className="h-3.5 w-3.5" /> : idx + 1}
                </span>
                <span
                  className={`text-xs font-medium leading-snug break-words ${
                    current
                      ? 'font-semibold text-gray-900 dark:text-slate-100'
                      : completed
                        ? 'text-emerald-700 dark:text-emerald-300'
                        : 'text-gray-500 dark:text-slate-400'
                  }`}
                >
                  {t(stage.labelKey)}
                </span>
              </li>
            );
          })}
        </ol>
      )}
    </section>
  );
}
