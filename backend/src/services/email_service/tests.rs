use super::templates::redact_smtp_error;
use super::*;

#[test]
fn sanitize_email_html_strips_scripts_handlers_and_javascript_urls() {
    let dirty = concat!(
        r#"<p><strong>Hello</strong> <a href="https://payrollmy.com">Portal</a>"#,
        r#" <a href="mailto:hr@example.com">HR</a></p>"#,
        r#"<script>alert(1)</script>"#,
        r#"<img src="https://example.com/a.png" onerror="alert(1)">"#,
        r#"<a href="javascript:alert(1)">bad-link</a>"#,
        r#"<iframe src="https://evil.example/frame"></iframe>"#,
    );
    let cleaned = sanitize_email_html(dirty);

    assert!(!cleaned.contains("<script"));
    assert!(!cleaned.contains("alert(1)"));
    assert!(!cleaned.contains("onerror"));
    assert!(!cleaned.to_ascii_lowercase().contains("javascript:"));
    assert!(!cleaned.contains("<iframe"));
    assert!(!cleaned.contains("<img"));

    assert!(cleaned.contains("<strong>Hello</strong>"));
    assert!(cleaned.contains("https://payrollmy.com"));
    assert!(cleaned.contains("mailto:hr@example.com"));
}

#[test]
fn substitute_variables_is_single_pass() {
    let rendered = substitute_variables(
        "Hello {{employee_name}} at {{company_name}}",
        "{{company_name}}",
        "EMP-001",
        "ali@example.com",
        "Engineer",
        "Engineering",
        "2026-01-01",
        "Acme Sdn Bhd",
    );
    assert_eq!(rendered, "Hello {{company_name}} at Acme Sdn Bhd");
}

#[test]
fn redact_smtp_error_hides_upstream_details() {
    assert_eq!(
        redact_smtp_error("SMTP not configured"),
        "SMTP not configured"
    );
    assert_eq!(
        redact_smtp_error("Invalid recipient address: bad@example"),
        "Invalid recipient email address"
    );
    assert_eq!(
        redact_smtp_error("535 5.7.8 auth failed user=admin@corp.internal host=10.0.0.5"),
        "SMTP delivery failed"
    );
}
