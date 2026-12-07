-- Per-company seasonal theme and platform default configuration.
-- Seasonal themes (festive palette + ambient motion) are configurable only by
-- platform/company administrators (`super_admin` and `admin`), whereas personal
-- light/dark appearance remains a per-user browser preference.

ALTER TABLE public.companies
    ADD COLUMN IF NOT EXISTS festive_theme character varying(20) NOT NULL DEFAULT 'none',
    ADD COLUMN IF NOT EXISTS festive_motion_enabled boolean NOT NULL DEFAULT true;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM pg_constraint
        WHERE conname = 'companies_festive_theme_check'
          AND conrelid = 'public.companies'::regclass
    ) THEN
        ALTER TABLE public.companies
            ADD CONSTRAINT companies_festive_theme_check
            CHECK (festive_theme IN ('none', 'auto', 'christmas', 'new_year', 'hari_raya', 'deepavali'));
    END IF;
END
$$;

INSERT INTO public.platform_settings (key, value)
VALUES
    ('festive_theme', 'none'),
    ('festive_motion_enabled', 'true')
ON CONFLICT (key) DO NOTHING;
