// Email / Letters
export type LetterType =
  | 'welcome'
  | 'offer'
  | 'appointment'
  | 'warning'
  | 'termination'
  | 'promotion'
  | 'general'
  | (string & {});

export interface EmailTemplate {
  id: string;
  company_id: string;
  name: string;
  letter_type: LetterType;
  subject: string;
  body_html: string;
  is_active: boolean | null;
  created_at: string;
  updated_at: string;
}

export interface CreateEmailTemplateRequest {
  name: string;
  letter_type: LetterType;
  subject: string;
  body_html: string;
}

export interface UpdateEmailTemplateRequest {
  name?: string;
  subject?: string;
  body_html?: string;
  is_active?: boolean;
}

// Mirrors the backend `EmailLogSummary`. `body_html` is deliberately absent:
// the welcome letter's body contains the account's initial password, and
// nothing in the app renders a stored body.
export interface EmailLog {
  id: string;
  company_id: string;
  employee_id: string | null;
  template_id: string | null;
  letter_type: string;
  recipient_email: string;
  recipient_name: string | null;
  subject: string;
  status: 'pending' | 'sent' | 'failed';
  error_message: string | null;
  sent_at: string | null;
  created_at: string;
  created_by: string | null;
  cc_emails?: string | null;
  bcc_emails?: string | null;
  reply_to?: string | null;
  attachment_filename?: string | null;
}

export interface SendLetterRequest {
  employee_id?: string;
  recipient_email?: string;
  recipient_name?: string;
  letter_type: LetterType;
  subject: string;
  body_html: string;
  template_id?: string;
  cc_emails?: string;
  bcc_emails?: string;
  reply_to?: string;
  attachment_url?: string;
  attachment_filename?: string;
}

export interface SendBulkLettersRequest {
  employee_ids: string[];
  letter_type: LetterType;
  subject: string;
  body_html: string;
  template_id?: string;
  cc_emails?: string;
  bcc_emails?: string;
  reply_to?: string;
  attachment_url?: string;
  attachment_filename?: string;
}

export interface BulkLetterFailure {
  employee_id: string;
  error: string;
}

export interface SendBulkLettersResponse {
  queued: number;
  skipped: number;
  errors: BulkLetterFailure[];
}

export interface PreviewLetterRequest {
  employee_id?: string;
  recipient_email?: string;
  recipient_name?: string;
  subject: string;
  body_html: string;
}

export interface PreviewLetterResponse {
  subject: string;
  body_html: string;
  recipient_email: string;
  recipient_name: string;
}
