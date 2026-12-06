import { useState } from 'react';
import { Link, useParams } from 'react-router';
import { BookOpen, Search, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { BrandLogo } from '@/components/ui/BrandLogo';
import { EmptyState } from '@/components/ui/EmptyState';
import { LanguageSwitcher } from '@/components/ui/LanguageSwitcher';
import { FestiveThemeSwitcher } from '@/components/ui/FestiveThemeSwitcher';
import { PageHeader } from '@/components/ui/PageHeader';
import { useAuth } from '@/context/AuthContext';
import type { PermissionKey } from '@/api/permissions';
import { userCan } from '@/hooks/usePermissions';
import { ROUTES } from '@/lib/routes';
import { articles, articleSlugs, helpPath, helpRoots, type HelpAudience } from './articles';

const PLATFORM_PERMISSIONS = new Set<PermissionKey>([
  'manage_companies',
  'manage_users',
  'manage_backups',
  'manage_platform_settings',
]);

export function HelpCentre({ audience }: { audience: HelpAudience }) {
  const { t, i18n } = useTranslation();
  const { user } = useAuth();
  const { slug } = useParams();
  const [query, setQuery] = useState('');
  const root = helpRoots[audience];
  const isPublic = audience === 'public';
  const Container = isPublic ? 'main' : 'div';

  const visibleSlugs = articleSlugs.filter((id) => {
    const article = articles[id];
    return (
      article.audience === audience &&
      (!article.requires ||
        article.requires.every(
          (permission) =>
            (PLATFORM_PERMISSIONS.has(permission) || Boolean(user?.company_id)) &&
            userCan(user, permission),
        ))
    );
  });
  const selected = visibleSlugs.find((id) => id === slug);
  const article = selected ? articles[selected] : undefined;
  const normalize = (value: string) =>
    value.normalize('NFKC').toLocaleLowerCase(i18n.resolvedLanguage);
  const terms = normalize(query.trim()).split(/\s+/).filter(Boolean);
  const matches = visibleSlugs.filter((id) => {
    const text = normalize(
      [
        t(`help.articles.${id}.title`),
        t(`help.articles.${id}.summary`),
        t(`help.articles.${id}.keywords`),
      ].join(' '),
    );
    return terms.every((term) => text.includes(term));
  });

  return (
    <Container
      className={
        isPublic
          ? 'festive-shell relative z-[1] mx-auto max-w-3xl min-h-[100dvh] px-4 pt-[max(1.5rem,env(safe-area-inset-top))] pb-[max(2rem,env(safe-area-inset-bottom))] sm:px-6'
          : 'max-w-3xl'
      }
    >
      {isPublic && (
        <header className="relative z-20 mb-5 flex flex-wrap items-center justify-between gap-2 pb-4 border-b border-[var(--border)]">
          <div className="flex items-center gap-3 min-w-0">
            <BrandLogo variant="lockup-auto" priority className="h-6 sm:h-7 w-auto shrink-0" />
            <Link className="btn-secondary" to={ROUTES.LOGIN}>
              {t('auth.signIn')}
            </Link>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            <FestiveThemeSwitcher variant="popover" showAppearanceToggle />
            <LanguageSwitcher />
          </div>
        </header>
      )}
      <PageHeader
        title={
          selected
            ? t(`help.articles.${selected}.title`)
            : t(slug ? 'help.unavailable' : 'help.title')
        }
        breadcrumbs={
          slug
            ? [
                { href: root, label: t('help.browse') },
                ...(selected ? [{ label: t(`help.articles.${selected}.title`) }] : []),
              ]
            : undefined
        }
      />
      {selected && article ? (
        <article className="card space-y-4">
          <p className="text-sm leading-relaxed text-[var(--foreground)]">
            {t(`help.articles.${selected}.summary`)}
          </p>
          <ol className="list-decimal space-y-3 ps-6 text-sm leading-relaxed text-[var(--foreground)]">
            {(['step1', 'step2', 'step3', 'step4', 'step5', 'step6'] as const)
              .filter((step) => i18n.exists(`help.articles.${selected}.${step}`))
              .map((step) => (
                <li key={step}>{t(`help.articles.${selected}.${step}`)}</li>
              ))}
          </ol>
          <p className="text-sm leading-relaxed text-[var(--muted-foreground)]">
            {t(`help.articles.${selected}.recovery`)}
          </p>
          {article.action && (
            <Link className="btn-primary w-full sm:w-auto" to={article.action.to}>
              {t(article.action.labelKey)}
            </Link>
          )}
        </article>
      ) : slug ? (
        <div className="card">
          <EmptyState
            icon={BookOpen}
            title={t('help.unavailable')}
            action={
              <Link className="btn-secondary w-full sm:w-auto" to={root}>
                {t('help.browse')}
              </Link>
            }
          />
        </div>
      ) : (
        <div className="space-y-5">
          <div className="filter-bar">
            <label className="block space-y-1.5">
              <span className="form-label !mb-0">{t('help.search')}</span>
              <div className="relative">
                <Search className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-[var(--subtle-foreground)]" aria-hidden="true" />
                <input
                  className={`form-input w-full !pl-9 ${query ? '!pr-11' : ''}`}
                  type="search"
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                />
                {query && (
                  <button
                    type="button"
                    onClick={() => setQuery('')}
                    aria-label={t('common.clear')}
                    title={t('common.clear')}
                    className="btn-ghost absolute right-0.5 top-1/2 -translate-y-1/2 min-w-11 sm:min-w-8 !p-0"
                  >
                    <X className="w-4 h-4" aria-hidden="true" />
                  </button>
                )}
              </div>
            </label>
          </div>
          {matches.length === 0 && (
            <div className="card" role="status">
              <EmptyState
                compact
                icon={Search}
                title={t('help.noResults')}
                action={
                  <div className="flex flex-wrap items-center justify-center gap-2">
                    {query && (
                      <button type="button" className="btn-secondary" onClick={() => setQuery('')}>
                        {t('help.clear')}
                      </button>
                    )}
                    {!isPublic && (
                      <Link className="btn-ghost" to={ROUTES.HELP}>
                        {t('help.topics.account')}
                      </Link>
                    )}
                  </div>
                }
              />
            </div>
          )}
          {[...new Set(matches.map((id) => articles[id].topic))].map((topic) => (
            <section key={topic} className="card">
              <div className="section-header !mb-1">
                <h2 className="section-title">{t(`help.topics.${topic}`)}</h2>
              </div>
              <ul className="divide-y divide-[var(--border)]">
                {matches
                  .filter((id) => articles[id].topic === topic)
                  .map((id) => (
                    <li key={id} className="relative py-3">
                      <Link
                        className="inline-flex items-center min-h-11 sm:min-h-0 rounded-md font-medium underline underline-offset-4 after:absolute after:inset-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                        to={helpPath(id)}
                      >
                        {t(`help.articles.${id}.title`)}
                      </Link>
                      <p className="mt-1 text-sm text-[var(--muted-foreground)]">
                        {t(`help.articles.${id}.summary`)}
                      </p>
                    </li>
                  ))}
              </ul>
            </section>
          ))}
        </div>
      )}
    </Container>
  );
}
