ALTER TABLE shift_templates ADD COLUMN is_open boolean NOT NULL DEFAULT false;
ALTER TABLE shift_templates DROP CONSTRAINT shift_templates_times_check,
    ADD CONSTRAINT shift_templates_times_check CHECK (
        (is_open AND start_time = TIME '00:00' AND end_time = TIME '00:00' AND grace_minutes = 0)
        OR (NOT is_open AND start_time <> end_time)
    );
ALTER TABLE employee_work_schedules DROP CONSTRAINT employee_work_schedules_open_check,
    ADD CONSTRAINT employee_work_schedules_open_check CHECK (NOT is_open OR (is_active AND NOT is_day_off));
