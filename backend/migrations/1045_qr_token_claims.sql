-- Reserve a kiosk QR at decode time so GPS / device-proof / Face ID can
-- finish after the displayed code rotates. One claim per employee per token.
--
-- Also give rotation grace a full 10 seconds after remint, capped at 45s
-- total token life. That change is in application SQL (see retire_for_kiosk_rotation);
-- this migration only adds the claim table.
--
-- Version 1045 sits above 1044. Do not reuse a retired version.

CREATE TABLE public.attendance_qr_token_claims (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    token_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    claimed_at timestamp with time zone DEFAULT now() NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    consumed_at timestamp with time zone,
    CONSTRAINT attendance_qr_token_claims_pkey PRIMARY KEY (id),
    CONSTRAINT attendance_qr_token_claims_token_employee_key UNIQUE (token_id, employee_id),
    CONSTRAINT attendance_qr_token_claims_company_id_fkey
        FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE,
    CONSTRAINT attendance_qr_token_claims_token_company_fkey
        FOREIGN KEY (token_id, company_id)
        REFERENCES public.attendance_qr_tokens(id, company_id) ON DELETE CASCADE,
    CONSTRAINT attendance_qr_token_claims_employee_company_fkey
        FOREIGN KEY (employee_id, company_id)
        REFERENCES public.employees(id, company_id) ON DELETE CASCADE
);

CREATE INDEX attendance_qr_token_claims_employee_idx
    ON public.attendance_qr_token_claims (company_id, employee_id);

CREATE INDEX attendance_qr_token_claims_expires_idx
    ON public.attendance_qr_token_claims (expires_at)
    WHERE consumed_at IS NULL;

CREATE TRIGGER attendance_qr_token_claims_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.attendance_qr_token_claims
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();
