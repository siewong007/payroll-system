-- A dated roster cell can select company hours, flexible attendance, or
-- snapshot a working shift. One-date days off continue to use migration 1048.
CREATE TABLE public.employee_dated_shifts (
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    work_date date NOT NULL,
    is_active boolean NOT NULL,
    is_open boolean NOT NULL,
    start_time time NOT NULL,
    end_time time NOT NULL,
    grace_minutes integer NOT NULL CHECK (grace_minutes BETWEEN 0 AND 120),
    shift_template_id uuid,
    created_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    PRIMARY KEY (employee_id, work_date),
    FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE,
    FOREIGN KEY (shift_template_id, company_id) REFERENCES public.shift_templates(id, company_id)
        ON DELETE SET NULL (shift_template_id),
    CHECK (NOT is_open OR is_active),
    CHECK (NOT is_active OR is_open OR start_time <> end_time)
);

CREATE TRIGGER employee_dated_shifts_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.employee_dated_shifts
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

-- Resolve a single date identically for the roster, check-in and absence jobs.
-- A temporary day off can be removed to reveal the underlying dated or weekly shift.
CREATE FUNCTION public.effective_employee_shift(person uuid, target date)
RETURNS TABLE (
    is_active boolean, is_day_off boolean, is_open boolean, start_time time,
    end_time time, grace_minutes integer, shift_template_id uuid, off_once boolean,
    has_date_override boolean
)
LANGUAGE sql STABLE ROWS 1 AS $$
    SELECT c.is_active, c.is_day_off, c.is_open, c.start_time, c.end_time,
           c.grace_minutes, c.shift_template_id, c.priority = 1, c.priority < 3
    FROM (
        SELECT true AS is_active, true AS is_day_off, false AS is_open,
               time '00:00' AS start_time, time '00:00' AS end_time, 0 AS grace_minutes,
               NULL::uuid AS shift_template_id, 1 AS priority
        FROM public.employee_shift_off_days o
        WHERE o.employee_id = person AND o.work_date = target
        UNION ALL
        SELECT s.is_active, false, s.is_open, s.start_time, s.end_time, s.grace_minutes,
               s.shift_template_id, 2
        FROM public.employee_dated_shifts s
        WHERE s.employee_id = person AND s.work_date = target
        UNION ALL
        (SELECT w.is_active, w.is_day_off, w.is_open, w.start_time, w.end_time, w.grace_minutes,
                w.shift_template_id, 3
         FROM public.employee_work_schedules w
         WHERE w.employee_id = person AND w.day_of_week = EXTRACT(DOW FROM target)::smallint
           AND w.effective_from <= target
         ORDER BY w.effective_from DESC LIMIT 1)
    ) c ORDER BY c.priority LIMIT 1
$$;
