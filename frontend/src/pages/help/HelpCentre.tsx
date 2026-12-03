import { useState } from 'react';
import { Link, useParams } from 'react-router';
import { useTranslation } from 'react-i18next';
import { LanguageSwitcher } from '@/components/ui/LanguageSwitcher';
import { PageHeader } from '@/components/ui/PageHeader';
import { useAuth } from '@/context/AuthContext';
import { userCan } from '@/hooks/usePermissions';
import { ROUTES } from '@/lib/routes';
import { articles, articleSlugs, helpPath, helpRoots, type HelpAudience } from './articles';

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
        (user?.company_id && article.requires.every((permission) => userCan(user, permission))))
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
    <Container className={isPublic ? 'mx-auto max-w-3xl px-4 py-8 sm:px-6' : 'max-w-3xl'}>
      {isPublic && (
        <div className="mb-4 flex items-center justify-between">
          <Link className="btn-secondary min-h-11" to={ROUTES.LOGIN}>
            {t('auth.signIn')}
          </Link>
          <LanguageSwitcher />
        </div>
      )}
      <PageHeader
        title={
          selected
            ? t(`help.articles.${selected}.title`)
            : t(slug ? 'help.unavailable' : 'help.title')
        }
        breadcrumbs={slug ? [{ href: root, label: t('help.browse') }] : undefined}
      />
      {selected && article ? (
        <article className="card space-y-4">
          <p>{t(`help.articles.${selected}.summary`)}</p>
          <ol className="list-decimal space-y-3 ps-6">
            {(['step1', 'step2', 'step3', 'step4', 'step5', 'step6'] as const)
              .filter((step) => i18n.exists(`help.articles.${selected}.${step}`))
              .map((step) => (
                <li key={step}>{t(`help.articles.${selected}.${step}`)}</li>
              ))}
          </ol>
          <p className="text-[var(--muted-foreground)]">
            {t(`help.articles.${selected}.recovery`)}
          </p>
          {article.action && (
            <Link className="btn-primary min-h-11" to={article.action.to}>
              {t(article.action.labelKey)}
            </Link>
          )}
        </article>
      ) : (
        !slug && (
          <div className="space-y-5">
            <label className="block space-y-2">
              <span className="block text-sm font-medium">{t('help.search')}</span>
              <input
                className="form-input w-full"
                type="search"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
              />
            </label>
            {matches.length === 0 && (
              <div className="card space-y-3">
                <p role="status">{t('help.noResults')}</p>
                {query && (
                  <button type="button" className="btn-secondary" onClick={() => setQuery('')}>
                    {t('help.clear')}
                  </button>
                )}
                {!isPublic && (
                  <Link className="block underline" to={ROUTES.HELP}>
                    {t('help.topics.account')}
                  </Link>
                )}
              </div>
            )}
            {[...new Set(matches.map((id) => articles[id].topic))].map((topic) => (
              <section key={topic} className="card">
                <h2 className="font-semibold">{t(`help.topics.${topic}`)}</h2>
                <ul className="mt-2 divide-y divide-[var(--border)]">
                  {matches
                    .filter((id) => articles[id].topic === topic)
                    .map((id) => (
                      <li key={id} className="py-3">
                        <Link
                          className="font-medium underline underline-offset-4"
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
        )
      )}
    </Container>
  );
}
