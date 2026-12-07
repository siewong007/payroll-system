mod mailer;
mod outbox;
mod system_emails;
mod templates;
#[cfg(test)]
mod tests;

pub use mailer::{
    EmailAttachment, EmailOptions, SharedMailer, load_company_attachment, send_email,
    send_letter_email,
};
pub use outbox::{
    dispatch_run_payslip_emails, enqueue_email, enqueue_email_with_mailer, process_outbox_batch,
    retry_email_log, send_bulk_letters, send_system_email_with_retry,
};
pub use system_emails::{
    WELCOME_LOG_PASSWORD_PLACEHOLDER, approval_email_html, default_welcome_html,
    dispatch_shift_published_emails, password_reset_html, rejection_email_html, send_welcome_email,
    shift_published_email_html, should_email_employee, welcome_log_html,
};
pub use templates::{
    LetterVariables, create_template, delete_template, employee_letter_variables,
    ensure_letter_variable_permissions, escape_html, format_company_address, get_template,
    is_valid_letter_type_for_company, list_email_logs, list_email_logs_filtered,
    list_email_logs_scoped, list_templates, sanitize_email_html, substitute_letter_variables,
    substitute_letter_variables_html, substitute_variables, substitute_variables_html,
    update_template,
};
