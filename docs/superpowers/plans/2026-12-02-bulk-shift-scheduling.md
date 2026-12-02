# Bulk shift scheduling

1. Cover creation, conflict resolution, stale reviews and transaction rollback against PostgreSQL.
2. Add company-scoped preview and publish endpoints under the existing work schedule permission. Reuse schedule version storage and record each changed employee in the same transaction.
3. Add staff selection, a template with selected weekdays, and a dated review to Attendance → Shifts. Show before and after values, require a decision for same-date conflicts, and refresh affected schedules after publication.
4. Exercise desktop and mobile selection through publication. Check repository formatting and frontend translations.
