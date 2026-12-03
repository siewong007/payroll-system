ALTER TABLE employee_attendance_devices
    ADD COLUMN key_algorithm text NOT NULL DEFAULT 'ES256'
    CHECK (key_algorithm = 'ES256');
