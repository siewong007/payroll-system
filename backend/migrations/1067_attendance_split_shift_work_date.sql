-- Work date of an attendance session. An overnight shift (personal shift
-- first, else the company default schedule) belongs to the date it starts on.
-- This migration only adds a function; no attendance rows are rewritten.
CREATE FUNCTION public.attendance_work_date(
    person uuid,
    company uuid,
    check_in timestamp with time zone,
    tz text
) RETURNS date
    LANGUAGE sql STABLE
    SET search_path TO 'pg_catalog', 'public', 'pg_temp'
    AS $$
    WITH local_clock AS (
        SELECT (check_in AT TIME ZONE tz) AS ts
    ),
    previous_plan AS (
        SELECT l.ts,
               l.ts::date AS local_day,
               CASE
                   WHEN ews.is_open IS TRUE THEN FALSE
                   WHEN ews.is_active IS TRUE THEN NOT ews.is_day_off
                   ELSE ws.start_time IS NOT NULL
               END AS working,
               CASE WHEN ews.is_active IS TRUE THEN ews.start_time ELSE ws.start_time END AS st,
               CASE WHEN ews.is_active IS TRUE THEN ews.end_time ELSE ws.end_time END AS en
        FROM local_clock l
        LEFT JOIN LATERAL public.effective_employee_shift(person, l.ts::date - 1) ews ON TRUE
        LEFT JOIN LATERAL (
            SELECT w.start_time, w.end_time
            FROM public.company_work_schedules w
            WHERE w.company_id = company AND w.is_default = TRUE
            LIMIT 1
        ) ws ON TRUE
    )
    SELECT CASE
               WHEN COALESCE(p.working AND p.en <= p.st AND p.ts::time < p.en, FALSE)
                   THEN p.local_day - 1
               ELSE p.local_day
           END
    FROM previous_plan p
$$;
