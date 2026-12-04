import { useQuery } from '@tanstack/react-query';
import { Building2, Check, ChevronDown } from 'lucide-react';
import { useState, useRef, useEffect, type ReactNode } from 'react';
import { useNavigate } from 'react-router';
import { useAuth } from '@/context/AuthContext';
import { useTranslation } from 'react-i18next';
import { getMyCompanies } from '@/api/admin';
import { Skeleton } from '@/components/ui/Skeleton';
import { toast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

export type CompanySwitcherVariant = 'sidebar' | 'header' | 'compact';

export function CompanySwitcher({ variant = 'sidebar' }: { variant?: CompanySwitcherVariant }) {
  const { user, switchCompany } = useAuth();
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [open, setOpen] = useState(false);
  const [switching, setSwitching] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const isHeader = variant === 'header';
  const isCompact = variant === 'compact';

  const { data: companies, isLoading } = useQuery({
    queryKey: ['my-companies'],
    queryFn: getMyCompanies,
    enabled: !!user,
  });

  useEffect(() => {
    const onPointerDown = (e: PointerEvent | MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    document.addEventListener('pointerdown', onPointerDown);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, []);

  const current = companies?.find((c) => c.id === user?.company_id);
  const canSwitch =
    !!companies &&
    (companies.length > 1 || (companies.length === 1 && user?.company_id !== companies[0].id));

  const handleSwitch = async (companyId: string) => {
    if (companyId === user?.company_id) {
      setOpen(false);
      return;
    }
    setSwitching(true);
    setOpen(false);
    try {
      await switchCompany(companyId);
      navigate('/', { replace: true });
    } catch (err) {
      toast.error(getErrorMessage(err));
    } finally {
      setSwitching(false);
    }
  };

  const frame = (inner: ReactNode) =>
    isHeader ? (
      <div ref={ref} className="relative min-w-0 w-full">
        {inner}
      </div>
    ) : isCompact ? (
      <div ref={ref} className="relative z-20 px-2.5 pt-2 pb-1 flex justify-center">
        {inner}
      </div>
    ) : (
      <div ref={ref} className="relative z-20 px-2.5 pt-2 pb-1">
        <p className="px-0.5 pb-1 text-[10px] font-medium uppercase tracking-[0.06em] text-[var(--subtle-foreground)]">
          {t('common.company')}
        </p>
        {inner}
      </div>
    );

  if (isLoading || !companies) {
    return frame(
      <div
        role="status"
        aria-label={t('common.loading')}
        className={
          isHeader
            ? 'h-11 w-full max-w-full rounded-md'
            : isCompact
              ? 'h-9 w-9 rounded-md'
              : 'h-10 w-full rounded-md'
        }
      >
        <Skeleton className="h-full w-full" />
      </div>,
    );
  }

  if (companies.length === 0) {
    return null;
  }

  const label = switching ? t('common.switching') : current?.name || t('common.selectCompany');
  const ariaLabel = `${t('common.company')}: ${label}`;

  if (!canSwitch) {
    return frame(
      <div
        title={isCompact ? label : undefined}
        className={
          isHeader
            ? 'flex items-center gap-1.5 min-h-11 max-w-full px-2 rounded-md text-left'
            : isCompact
              ? 'flex h-9 w-9 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--card)]'
              : 'w-full flex items-center gap-2 px-2.5 py-2 rounded-md border border-[var(--border)] bg-[var(--card)] text-left'
        }
        aria-label={ariaLabel}
      >
        <Building2 className="w-3.5 h-3.5 text-[var(--accent-1)] shrink-0" aria-hidden="true" />
        {!isCompact && (
          <span className="text-xs font-medium text-[var(--foreground)] truncate">
            {current?.name || t('common.company')}
          </span>
        )}
      </div>,
    );
  }

  return frame(
    <>
      <button
        type="button"
        onClick={() => setOpen(!open)}
        disabled={switching}
        title={isCompact ? label : undefined}
        aria-expanded={open}
        aria-haspopup="listbox"
        aria-label={ariaLabel}
        className={
          isHeader
            ? 'w-full max-w-full min-h-11 flex items-center gap-1.5 px-2 rounded-md border border-[var(--border)] bg-[var(--card)] hover:border-[var(--border-strong)] transition-all-fast text-left'
            : isCompact
              ? 'flex h-9 w-9 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--card)] hover:border-[var(--border-strong)] transition-all-fast'
              : 'w-full flex items-center gap-2 px-2.5 py-2 rounded-md border border-[var(--border)] bg-[var(--card)] hover:border-[var(--border-strong)] transition-all-fast text-left'
        }
      >
        <Building2 className="w-3.5 h-3.5 text-[var(--accent-1)] shrink-0" aria-hidden="true" />
        {!isCompact && (
          <>
            <span className="text-xs font-medium text-[var(--foreground)] truncate flex-1">
              {label}
            </span>
            <ChevronDown
              className={`w-3.5 h-3.5 text-[var(--muted-foreground)] shrink-0 transition-transform duration-150 ${open ? 'rotate-180' : ''}`}
              aria-hidden="true"
            />
          </>
        )}
      </button>

      {open && (
        <div
          role="listbox"
          aria-label={t('common.selectCompany')}
          className={
            isHeader
              ? 'animate-drop-in absolute left-0 top-full mt-1 min-w-full w-max max-w-[min(18rem,calc(100vw-2rem))] rounded-lg border border-[var(--border)] bg-[var(--card)] shadow-md z-50 py-1 max-h-48 overflow-y-auto scrollbar-thin'
              : isCompact
                ? 'animate-drop-in absolute left-full top-0 ml-2 w-max min-w-[12rem] max-w-[16rem] rounded-lg border border-[var(--border)] bg-[var(--card)] shadow-md z-50 py-1 max-h-48 overflow-y-auto scrollbar-thin'
                : 'animate-drop-in absolute left-2.5 right-2.5 top-full mt-1 rounded-lg border border-[var(--border)] bg-[var(--card)] shadow-md z-50 py-1 max-h-48 overflow-y-auto scrollbar-thin'
          }
        >
          {companies.map((c) => {
            const isCurrent = c.id === user?.company_id;
            return (
              <button
                key={c.id}
                type="button"
                role="option"
                aria-selected={isCurrent}
                onClick={() => void handleSwitch(c.id)}
                className={`w-full flex items-center gap-2 text-left min-h-11 sm:min-h-8 px-3 py-2 text-xs transition-colors ${
                  isCurrent
                    ? 'bg-[var(--accent-soft)] text-[var(--foreground)] font-medium'
                    : 'text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)]'
                }`}
              >
                <span className="truncate flex-1">{c.name}</span>
                {isCurrent && (
                  <Check
                    className="w-3.5 h-3.5 text-[var(--accent-1)] shrink-0"
                    aria-hidden="true"
                  />
                )}
              </button>
            );
          })}
        </div>
      )}
    </>,
  );
}
