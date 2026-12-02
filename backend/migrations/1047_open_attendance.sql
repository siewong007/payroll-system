ALTER TABLE employee_work_schedules
    ADD COLUMN is_open boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT employee_work_schedules_open_check
        CHECK (NOT is_open OR (is_active AND NOT is_day_off AND shift_template_id IS NULL));
