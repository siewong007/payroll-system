-- Default companies to inherit the platform seasonal theme unless overridden,
-- and add Chinese New Year as a curated seasonal theme option.

ALTER TABLE public.companies
    DROP CONSTRAINT IF EXISTS companies_festive_theme_check;

ALTER TABLE public.companies
    ADD CONSTRAINT companies_festive_theme_check
    CHECK (festive_theme IN ('inherit', 'none', 'auto', 'christmas', 'new_year', 'chinese_new_year', 'hari_raya', 'deepavali'));

ALTER TABLE public.companies
    ALTER COLUMN festive_theme SET DEFAULT 'inherit';

UPDATE public.companies
SET festive_theme = 'inherit'
WHERE festive_theme = 'none';
