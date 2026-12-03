-- One calendar date off for one employee.
--
-- The weekly pattern in employee_work_schedules is unchanged. A row here
-- covers that date only: check-in shows a day off, and auto-absent skips it.
-- The next week uses the weekday pattern again.
--
-- Version 1048 sits above 1047. Do not reuse a retired version.

CREATE TABLE public.employee_shift_off_days (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    work_date date NOT NULL,
    created_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT employee_shift_off_days_pkey PRIMARY KEY (id),
    CONSTRAINT employee_shift_off_days_employee_date_key UNIQUE (employee_id, work_date),
    CONSTRAINT employee_shift_off_days_company_id_fkey
        FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE,
    CONSTRAINT employee_shift_off_days_employee_company_fkey
        FOREIGN KEY (employee_id, company_id)
        REFERENCES public.employees(id, company_id) ON DELETE CASCADE,
    CONSTRAINT employee_shift_off_days_created_by_fkey
        FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL
);

CREATE INDEX employee_shift_off_days_company_date_idx
    ON public.employee_shift_off_days (company_id, work_date);

CREATE TRIGGER employee_shift_off_days_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.employee_shift_off_days
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();
