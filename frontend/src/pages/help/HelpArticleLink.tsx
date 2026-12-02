import { Link } from 'react-router';
import { useTranslation } from 'react-i18next';
import { helpPath, type HelpSlug } from './articles';

export function HelpArticleLink({ slug }: { slug: HelpSlug }) {
  const { t } = useTranslation();
  return (
    <Link className="btn-secondary min-h-11" to={helpPath(slug)} target="_blank" rel="noopener">
      {t(`help.articles.${slug}.title`)}
      <span className="sr-only"> {t('help.newTab')}</span>
    </Link>
  );
}
