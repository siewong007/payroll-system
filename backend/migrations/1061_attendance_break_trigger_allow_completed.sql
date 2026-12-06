-- Forward migration 1061: Refine INV-09 attendance_breaks trigger so live open
-- break punches (`ended_at IS NULL`) remain forbidden on checked-out records
-- while valid completed historical breaks (`ended_at IS NOT NULL`, e.g. from
-- seeds or data imports) are permitted as long as they do not extend past
-- `check_out_at`.
-- Version 1061 sits above 1060. Do not reuse or modify deployed migrations.

CREATE OR REPLACE FUNCTION public.enforce_attendance_break_on_open_record()
RETURNS trigger
LANGUAGE plpgsql
SET search_path TO 'public', 'pg_temp'
AS $$
BEGIN
    IF NEW.ended_at IS NULL THEN
        IF EXISTS (
            SELECT 1
            FROM public.attendance_records ar
            WHERE ar.id = NEW.attendance_record_id
              AND ar.company_id = NEW.company_id
              AND ar.check_out_at IS NOT NULL
        ) THEN
            RAISE EXCEPTION 'Cannot start a break on a checked-out attendance record'
                USING ERRCODE = 'check_violation';
        END IF;
    ELSE
        IF EXISTS (
            SELECT 1
            FROM public.attendance_records ar
            WHERE ar.id = NEW.attendance_record_id
              AND ar.company_id = NEW.company_id
              AND ar.check_out_at IS NOT NULL
              AND NEW.ended_at > ar.check_out_at
        ) THEN
            RAISE EXCEPTION 'Cannot record a break ending after attendance check-out'
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
