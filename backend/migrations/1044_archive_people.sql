-- Archive people who have left, without soft-deleting them.
--
-- `archived_at` hides the person from every role except admin and super_admin.
-- `deleted_at` stays null so payroll history, payslips, and statutory rows keep
-- their employee. Login also requires `archived_at IS NULL`, so turning
-- `is_active` back on does not reopen the account.
--
-- Version 1044 sits above 1043. Do not reuse a retired version.
--
-- Former receptionist supervisor EMP02. The updates are a no-op where these
-- ids do not exist.

ALTER TABLE public.users ADD COLUMN archived_at timestamp with time zone;
ALTER TABLE public.employees ADD COLUMN archived_at timestamp with time zone;

UPDATE public.employees
SET archived_at = COALESCE(archived_at, now()),
    is_active = FALSE,
    date_resigned = COALESCE(date_resigned, CURRENT_DATE),
    updated_at = now()
WHERE id = '4ad941bd-9cc1-4bdf-b977-defff659160c'
  AND deleted_at IS NULL;

UPDATE public.users
SET archived_at = COALESCE(archived_at, now()),
    is_active = FALSE,
    updated_at = now()
WHERE deleted_at IS NULL
  AND (
    id = 'ad4deb1a-d89b-48e7-ad30-13ccb1238f2f'
    OR employee_id = '4ad941bd-9cc1-4bdf-b977-defff659160c'
  );

UPDATE public.user_sessions
SET revoked_at = now()
WHERE revoked_at IS NULL
  AND user_id IN (
    SELECT id FROM public.users
    WHERE id = 'ad4deb1a-d89b-48e7-ad30-13ccb1238f2f'
       OR employee_id = '4ad941bd-9cc1-4bdf-b977-defff659160c'
  );

UPDATE public.refresh_tokens
SET revoked = TRUE,
    revoked_at = now()
WHERE revoked = FALSE
  AND user_id IN (
    SELECT id FROM public.users
    WHERE id = 'ad4deb1a-d89b-48e7-ad30-13ccb1238f2f'
       OR employee_id = '4ad941bd-9cc1-4bdf-b977-defff659160c'
  );
