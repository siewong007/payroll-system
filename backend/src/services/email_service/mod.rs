mod mailer;
mod outbox;
mod system_emails;
mod templates;
#[cfg(test)]
mod tests;

pub use mailer::{SharedMailer, send_email};
pub use outbox::{
    enqueue_email, enqueue_email_with_mailer, process_outbox_batch, send_system_email_with_retry,
};
pub use system_emails::{
    WELCOME_LOG_PASSWORD_PLACEHOLDER, approval_email_html, default_welcome_html,
    password_reset_html, send_welcome_email, welcome_log_html,
};
pub use templates::{
    create_template, delete_template, escape_html, get_template, list_email_logs,
    list_email_logs_scoped, list_templates, sanitize_email_html, substitute_variables,
    substitute_variables_html, update_template,
};
