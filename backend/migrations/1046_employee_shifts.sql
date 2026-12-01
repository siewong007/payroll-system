-- Per-employee shift scheduling.
--
-- * `shift_templates`: named, reusable shift timings per company (e.g.
--   "Morning 07:00-15:00", "Night 22:00-07:00"). Assigning a template copies
--   its timings onto the employee's week, so editing a template later never
--   rewrites a schedule that is already in force.
-- * `employee_work_schedules` becomes versioned: every saved week is a set of
--   seven rows sharing one `effective_from` date. The row in force for a date
--   is the latest one with `effective_from <= date` for that weekday, so a
--   shift change from next Monday leaves earlier dates (and the statuses
--   already recorded on them) untouched.
--   - `is_active = FALSE`  : use the company default schedule that weekday.
--   - `is_day_off = TRUE`  : scheduled rest day (never late, never auto-absent).
--   - otherwise            : the employee's own start / end / grace.
--   `end_time <= start_time` means the shift ends the next day (overnight).
--
-- Existing rows keep their meaning: they become a version effective since
-- 1970-01-01.
--
-- Version 1046 sits above 1045. Do not reuse a retired version.

CREATE TABLE public.shift_templates (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(60) NOT NULL,
    start_time time without time zone NOT NULL,
    end_time time without time zone NOT NULL,
    grace_minutes integer DEFAULT 15 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT shift_templates_pkey PRIMARY KEY (id),
    CONSTRAINT shift_templates_id_company_key UNIQUE (id, company_id),
    CONSTRAINT shift_templates_company_id_fkey
        FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE,
    CONSTRAINT shift_templates_grace_check CHECK (grace_minutes BETWEEN 0 AND 120),
    CONSTRAINT shift_templates_times_check CHECK (start_time <> end_time)
);

CREATE UNIQUE INDEX shift_templates_company_name_key
    ON public.shift_templates (company_id, lower(name));

CREATE TRIGGER shift_templates_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.shift_templates
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

ALTER TABLE public.employee_work_schedules
    ADD COLUMN effective_from date DEFAULT DATE '1970-01-01' NOT NULL,
    ADD COLUMN is_day_off boolean DEFAULT false NOT NULL,
    ADD COLUMN shift_template_id uuid,
    ADD COLUMN created_by uuid;

ALTER TABLE public.employee_work_schedules
    DROP CONSTRAINT employee_work_schedules_employee_id_day_of_week_key;

ALTER TABLE public.employee_work_schedules
    ADD CONSTRAINT employee_work_schedules_employee_day_effective_key
        UNIQUE (employee_id, day_of_week, effective_from);

ALTER TABLE public.employee_work_schedules
    ADD CONSTRAINT employee_work_schedules_template_fkey
        FOREIGN KEY (shift_template_id, company_id)
        REFERENCES public.shift_templates(id, company_id)
        ON DELETE SET NULL (shift_template_id);

ALTER TABLE public.employee_work_schedules
    ADD CONSTRAINT employee_work_schedules_created_by_fkey
        FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

CREATE INDEX idx_employee_work_schedules_template
    ON public.employee_work_schedules (shift_template_id)
    WHERE shift_template_id IS NOT NULL;
