-- 1065: attendance enrolment gate, payroll-period lock, stale check-in auto-close,
-- early-leave tracking, and an attendance job run log.
--
-- * attendance_enrolled(person): an employee takes part in attendance once they
--   have a personal shift (weekly schedule, dated shift or day off) or at least
--   one real (non-absent) attendance record. The auto-absent job only marks
--   enrolled staff, for every company calendar.
-- * attendance_period_locked(person, date): true while a payroll run that paid
--   this employee covers the date and is processing/processed/submitted/
--   approved/paid. Cancelling (or reversing) the run lifts the lock. Jobs and
--   the HR API refuse to write attendance inside a locked period.
-- * attendance_early_leave_minutes(...): minutes a present/late session ended
--   before the effective shift (or company default schedule) end, beyond the
--   grace period. NULL when not early or when there is no schedule that day.
-- * auto_closed_at: set by the nightly stale check-in closer. The closer records
--   no hours (hours_worked = 0, overtime_hours = 0); the row stays flagged for
--   HR review until a correction supplies the real check-out.

ALTER TABLE public.attendance_records
    ADD COLUMN auto_closed_at timestamp with time zone,
    ADD COLUMN early_leave_minutes integer;

ALTER TABLE public.attendance_records
    ADD CONSTRAINT attendance_records_early_leave_minutes_check
        CHECK (early_leave_minutes IS NULL OR (early_leave_minutes > 0 AND early_leave_minutes <= 1440));

CREATE INDEX idx_attendance_records_company_auto_closed
    ON public.attendance_records USING btree (company_id, check_in_at DESC)
    WHERE auto_closed_at IS NOT NULL;

CREATE INDEX idx_attendance_records_company_early_leave
    ON public.attendance_records USING btree (company_id, check_in_at DESC)
    WHERE early_leave_minutes IS NOT NULL;

CREATE TABLE public.attendance_job_runs (
    id uuid DEFAULT uuidv7() NOT NULL PRIMARY KEY,
    job text NOT NULL,
    company_id uuid REFERENCES public.companies(id) ON DELETE CASCADE,
    target_date date,
    started_at timestamp with time zone NOT NULL DEFAULT now(),
    finished_at timestamp with time zone NOT NULL DEFAULT now(),
    affected integer NOT NULL DEFAULT 0,
    succeeded boolean NOT NULL,
    error text,
    CONSTRAINT attendance_job_runs_job_check CHECK (job IN ('auto_absent', 'auto_absent_late_shift', 'auto_close_stale')),
    CONSTRAINT attendance_job_runs_affected_check CHECK (affected >= 0),
    CONSTRAINT attendance_job_runs_error_len_check CHECK (error IS NULL OR char_length(error) <= 500),
    CONSTRAINT attendance_job_runs_order_check CHECK (finished_at >= started_at)
);

CREATE INDEX idx_attendance_job_runs_company_job_started
    ON public.attendance_job_runs USING btree (company_id, job, started_at DESC);

CREATE INDEX idx_attendance_job_runs_started
    ON public.attendance_job_runs USING btree (started_at);

CREATE FUNCTION public.attendance_enrolled(person uuid) RETURNS boolean
    LANGUAGE sql STABLE
    SET search_path TO 'pg_catalog', 'public', 'pg_temp'
    AS $$
    SELECT EXISTS (SELECT 1 FROM public.employee_work_schedules w
                   WHERE w.employee_id = person AND w.is_active)
        OR EXISTS (SELECT 1 FROM public.employee_dated_shifts s
                   WHERE s.employee_id = person)
        OR EXISTS (SELECT 1 FROM public.employee_shift_off_days o
                   WHERE o.employee_id = person)
        OR EXISTS (SELECT 1 FROM public.attendance_records ar
                   WHERE ar.employee_id = person AND ar.status <> 'absent')
$$;

CREATE FUNCTION public.attendance_period_locked(person uuid, target date) RETURNS boolean
    LANGUAGE sql STABLE
    SET search_path TO 'pg_catalog', 'public', 'pg_temp'
    AS $$
    SELECT EXISTS (
        SELECT 1
        FROM public.payroll_items pi
        JOIN public.payroll_runs pr ON pr.id = pi.payroll_run_id
        WHERE pi.employee_id = person
          AND pr.status IN ('processing', 'processed', 'pending_approval', 'approved', 'paid')
          AND target BETWEEN pr.period_start AND pr.period_end
    )
$$;

-- The shift a session belongs to: yesterday's overnight shift when the
-- check-in falls inside it (arrivals up to 6 hours early count, matching
-- shift_rules::EARLY_WINDOW_MINUTES), otherwise the shift of the check-in's
-- local date. Personal shift first, company default schedule on a working day
-- second; no row when the employee has no schedule that day.
CREATE FUNCTION public.attendance_session_shift(
    person uuid,
    company uuid,
    check_in timestamp with time zone,
    tz text
) RETURNS TABLE(starts_at timestamp with time zone, ends_at timestamp with time zone, grace_minutes integer)
    LANGUAGE sql STABLE ROWS 1
    SET search_path TO 'pg_catalog', 'public', 'pg_temp'
    AS $$
    WITH d AS (
        SELECT (check_in AT TIME ZONE tz)::date - v.k AS day, v.k
        FROM (VALUES (0), (1)) v(k)
    ),
    plan AS (
        SELECT d.day, d.k,
               CASE
                   WHEN ews.is_active IS TRUE THEN NOT ews.is_day_off AND NOT ews.is_open
                   ELSE ws.start_time IS NOT NULL
                        AND COALESCE(
                            wdc.is_working_day,
                            NOT EXISTS (SELECT 1 FROM public.working_day_config w WHERE w.company_id = company)
                                AND EXTRACT(DOW FROM d.day)::int BETWEEN 1 AND 5
                        )
               END AS has_plan,
               CASE WHEN ews.is_active IS TRUE THEN ews.start_time ELSE ws.start_time END AS st,
               CASE WHEN ews.is_active IS TRUE THEN ews.end_time ELSE ws.end_time END AS en,
               COALESCE(CASE WHEN ews.is_active IS TRUE THEN ews.grace_minutes ELSE ws.grace_minutes END, 0) AS gr
        FROM d
        LEFT JOIN LATERAL public.effective_employee_shift(person, d.day) ews ON TRUE
        LEFT JOIN public.company_work_schedules ws
               ON ws.company_id = company AND ws.is_default = TRUE
        LEFT JOIN public.working_day_config wdc
               ON wdc.company_id = company AND wdc.day_of_week = EXTRACT(DOW FROM d.day)::int
    ),
    windows AS (
        SELECT p.k, GREATEST(p.gr, 0) AS gr,
               (p.day + p.st) AT TIME ZONE tz AS starts_at,
               ((p.day + p.st)
                + CASE WHEN p.en > p.st THEN p.en - p.st ELSE p.en - p.st + INTERVAL '1 day' END
               ) AT TIME ZONE tz AS ends_at
        FROM plan p
        WHERE p.has_plan AND p.st IS NOT NULL AND p.en IS NOT NULL
    )
    SELECT w.starts_at, w.ends_at, w.gr
    FROM windows w
    WHERE (w.k = 1 AND check_in >= w.starts_at - INTERVAL '6 hours' AND check_in < w.ends_at)
       OR w.k = 0
    ORDER BY w.k DESC
    LIMIT 1
$$;

CREATE FUNCTION public.attendance_early_leave_minutes(
    person uuid,
    company uuid,
    check_in timestamp with time zone,
    check_out timestamp with time zone,
    record_status text,
    tz text
) RETURNS integer
    LANGUAGE sql STABLE
    SET search_path TO 'pg_catalog', 'public', 'pg_temp'
    AS $$
    SELECT LEAST(1440, CEIL(EXTRACT(EPOCH FROM (s.ends_at - check_out)) / 60.0))::int
    FROM public.attendance_session_shift(person, company, check_in, tz) s
    WHERE check_out IS NOT NULL
      AND record_status IN ('present', 'late')
      AND check_out < s.ends_at - make_interval(mins => s.grace_minutes)
$$;

-- Backfill early leave for closed present/late sessions with the same function
-- the check-out path uses. Rows inside a locked payroll period are left as they
-- are (the run that used them is not rewritten).
UPDATE public.attendance_records ar
SET early_leave_minutes = public.attendance_early_leave_minutes(
        ar.employee_id, ar.company_id, ar.check_in_at, ar.check_out_at, ar.status, z.tz)
FROM (
    SELECT c.id AS company_id,
           COALESCE((SELECT ws.timezone FROM public.company_work_schedules ws
                     WHERE ws.company_id = c.id AND ws.is_default = TRUE LIMIT 1),
                    'Asia/Kuala_Lumpur') AS tz
    FROM public.companies c
) z
WHERE z.company_id = ar.company_id
  AND ar.check_out_at IS NOT NULL
  AND ar.status IN ('present', 'late')
  AND NOT public.attendance_period_locked(ar.employee_id, (ar.check_in_at AT TIME ZONE z.tz)::date)
  AND public.attendance_early_leave_minutes(
        ar.employee_id, ar.company_id, ar.check_in_at, ar.check_out_at, ar.status, z.tz) IS NOT NULL;
