# Shift planner implementation plan

1. Add a component regression test for opening a date between two future versions, applying a template to selected days and reviewing the save. Make the selected roster date drive the editor, preserve inherited days outside the selection and protect dirty drafts.
2. Add a weekly view using up to seven date-keyed reads of the existing overview API. Reuse the day view as the mobile agenda and add department filtering. Test week navigation across an effective-date boundary and opening a dated cell.
3. Review the proposed recurring schedule against the version effective on the destination date. Keep edits available after save failures and refresh the roster after success. Run the frontend suite, typecheck, lint and production build.
