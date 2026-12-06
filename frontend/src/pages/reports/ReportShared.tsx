export function SummaryField({ label, value }: { label: string; value: string }) {
  return (
    <div className="min-w-0">
      <p className="text-xs text-[var(--muted-foreground)] uppercase tracking-wide">{label}</p>
      <p className="text-sm font-medium text-[var(--foreground)] mt-0.5 tabular-nums break-words">{value}</p>
    </div>
  );
}

export function SummaryCard({
  label,
  value,
  sub,
  className,
}: {
  label: string;
  value: string;
  sub?: string;
  className?: string;
}) {
  return (
    <div className="kpi-card !px-4 !py-3 min-w-0">
      <p className="text-xs text-[var(--muted-foreground)] uppercase tracking-wide truncate">{label}</p>
      <p
        title={value}
        className={`text-sm font-semibold mt-1 tabular-nums truncate ${className || 'text-[var(--foreground)]'}`}
      >
        {value}
      </p>
      {sub && (
        <p className="text-xs text-[var(--muted-foreground)] mt-0.5 tabular-nums truncate">{sub}</p>
      )}
    </div>
  );
}
