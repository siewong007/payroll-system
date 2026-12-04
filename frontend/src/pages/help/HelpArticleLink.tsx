import { Link } from 'react-router';
import { CircleHelp } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { helpPath, type HelpSlug } from './articles';

export function HelpArticleLink({
  slug,
  compact = false,
}: {
  slug: HelpSlug;
  compact?: boolean;
}) {
  const { t } = useTranslation();
  const title = t(`help.articles.${slug}.title`);
  return (
    <Link
      className={
        compact
          ? 'btn-secondary min-h-11 min-w-11 !px-2.5 sm:!px-3.5 shrink-0'
          : 'btn-secondary min-h-11'
      }
      to={helpPath(slug)}
      aria-label={compact ? title : undefined}
      title={compact ? title : undefined}
    >
      <CircleHelp className="w-4 h-4 shrink-0 text-[var(--muted-foreground)]" aria-hidden="true" />
      <span className={compact ? 'hidden sm:inline' : undefined}>{title}</span>
    </Link>
  );
}
