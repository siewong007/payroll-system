import type { LetterType } from '@/types';

export const LETTER_TYPE_VALUES: LetterType[] = [
  'general', 'offer', 'appointment', 'warning', 'termination', 'promotion',
];

// i18n-ok: merge-field identifiers are API placeholders, not prose copy
export const MERGE_VARIABLES = [
  '{{employee_name}}',
  '{{employee_number}}',
  '{{employee_email}}',
  '{{designation}}',
  '{{department}}',
  '{{date_joined}}',
  '{{company_name}}',
  '{{basic_salary}}',
  '{{ic_number}}',
  '{{date_resigned}}',
  '{{today_date}}',
  '{{company_address}}',
  '{{probation_end_date}}',
];

export const HISTORY_PER_PAGE = 20;

// i18n-ok: DEFAULT_TEMPLATES is seeded email *content* the admin edits before
// sending — document text, not UI copy.
export const DEFAULT_TEMPLATES: Record<LetterType, { subject: string; body: string }> = {
  general: {
    subject: '',  // i18n-ok: email template content
    body: '<p>Dear <strong>{{employee_name}}</strong>,</p><p></p><p>Best regards,<br>{{company_name}}</p>',  // i18n-ok: email template content
  },
  welcome: {
    subject: 'Welcome to {{company_name}}',  // i18n-ok: email template content
    body: '<p>Dear <strong>{{employee_name}}</strong>,</p><p>Welcome to <strong>{{company_name}}</strong>! We are delighted to have you join our team.</p><p>Your employee number is <strong>{{employee_number}}</strong> and your start date is <strong>{{date_joined}}</strong>.</p><p>Best regards,<br>{{company_name}} HR Team</p>',  // i18n-ok: email template content
  },
  offer: {
    subject: 'Offer of Employment - {{company_name}}',  // i18n-ok: email template content
    body: '<p>Dear <strong>{{employee_name}}</strong>,</p><p>We are pleased to extend this offer of employment for the position of <strong>{{designation}}</strong> in the <strong>{{department}}</strong> department at <strong>{{company_name}}</strong>.</p><p><strong>Start Date:</strong> {{date_joined}}</p><p>Please review the terms and conditions of this offer. We look forward to welcoming you to the team.</p><p>Sincerely,<br>{{company_name}} HR Team</p>',  // i18n-ok: email template content
  },
  appointment: {
    subject: 'Appointment Letter - {{company_name}}',  // i18n-ok: email template content
    body: '<p>Dear <strong>{{employee_name}}</strong>,</p><p>Following your acceptance of our offer, we are pleased to formally appoint you as <strong>{{designation}}</strong> in the <strong>{{department}}</strong> department at <strong>{{company_name}}</strong>.</p><p><strong>Employee Number:</strong> {{employee_number}}<br><strong>Date of Joining:</strong> {{date_joined}}</p><p>This letter serves as formal confirmation of your employment. The detailed terms and conditions are as discussed.</p><p>We look forward to your contributions to the team.</p><p>Best regards,<br>{{company_name}} HR Team</p>',  // i18n-ok: email template content
  },
  warning: {
    subject: 'Warning Letter - {{company_name}}',  // i18n-ok: email template content
    body: '<p>Dear <strong>{{employee_name}}</strong>,</p><p>Employee Number: <strong>{{employee_number}}</strong><br>Department: <strong>{{department}}</strong></p><p>This letter serves as a formal warning regarding [describe the issue]. This behaviour/performance is in violation of company policy.</p><p>We expect immediate improvement. Failure to comply may result in further disciplinary action.</p><p>Please acknowledge receipt of this letter.</p><p>Regards,<br>{{company_name}} HR Department</p>',  // i18n-ok: email template content
  },
  termination: {
    subject: 'Termination of Employment - {{company_name}}',  // i18n-ok: email template content
    body: '<p>Dear <strong>{{employee_name}}</strong>,</p><p>Employee Number: <strong>{{employee_number}}</strong><br>Department: <strong>{{department}}</strong></p><p>We regret to inform you that your employment with <strong>{{company_name}}</strong> is terminated effective [last working day].</p><p><strong>Reason:</strong> [Describe reason]</p><p>Please arrange to return all company property. Settlement of your final pay and benefits will be processed accordingly.</p><p>Regards,<br>{{company_name}} HR Department</p>',  // i18n-ok: email template content
  },
  promotion: {
    subject: 'Congratulations on Your Promotion - {{company_name}}',  // i18n-ok: email template content
    body: '<p>Dear <strong>{{employee_name}}</strong>,</p><p>We are delighted to inform you that you have been promoted to the position of <strong>[New Position]</strong> effective [effective date].</p><p>This promotion is in recognition of your hard work and contributions to <strong>{{company_name}}</strong>.</p><p>Your new role will include [briefly describe new responsibilities].</p><p>Congratulations and best wishes in your new role!</p><p>Best regards,<br>{{company_name}} HR Team</p>',  // i18n-ok: email template content
  },
};

export type RecipientMode = 'employee' | 'custom' | 'bulk';
export type LetterTab = 'compose' | 'history' | 'templates';
