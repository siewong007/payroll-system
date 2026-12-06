use super::restore::*;
use super::validate::*;
use super::*;
use crate::core::upload_path;

use base64::Engine;

use crate::models::backup::{DocumentExport, EmployeeAllowanceExport};
use crate::repositories::user_companies;
use crate::tests::support::{
    seed_company, seed_employee, seed_payroll_group, seed_user, skip_if_no_db,
};

const TEST_UUID: &str = "6c2e7095-7995-44c1-9580-6a751e18ebef";

/// Build the archive row a forger would append: a recurring, active earning
/// line pointing at an employee the archive does not contain.
fn forged_allowance(employee_id: Uuid) -> EmployeeAllowanceExport {
    EmployeeAllowanceExport {
        id: Uuid::new_v4(),
        employee_id,
        category: "earning".into(),
        name: "Injected allowance".into(),
        description: None,
        amount: 999_999,
        is_taxable: Some(true),
        is_recurring: Some(true),
        effective_from: crate::core::datetime::ymd(2020, 1, 1).unwrap(),
        effective_to: None,
        is_active: Some(true),
        pay_component_id: None,
        created_at: OffsetDateTime::now_utc(),
        updated_at: OffsetDateTime::now_utc(),
    }
}

/// A document row as it arrives in an archive: `file_url` is whatever the
/// author of the file put there.
fn document_export(title: &str, file_url: &str) -> DocumentExport {
    DocumentExport {
        id: Uuid::new_v4(),
        company_id: Uuid::new_v4(),
        employee_id: None,
        category_id: None,
        title: title.into(),
        description: None,
        file_name: "handbook.pdf".into(),
        file_url: file_url.into(),
        file_size: None,
        mime_type: None,
        status: "active".into(),
        issue_date: None,
        expiry_date: None,
        is_confidential: None,
        tags: None,
        deleted_at: None,
        created_at: OffsetDateTime::now_utc(),
        updated_at: OffsetDateTime::now_utc(),
    }
}

async fn count_allowances_for_employee(pool: &PgPool, employee_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM employee_allowances WHERE employee_id = $1")
        .bind(employee_id)
        .fetch_one(pool)
        .await
        .expect("count allowances")
}

#[test]
fn legacy_deleted_suffix_is_removed_before_length_validation() {
    let legacy_number = format!("EMPTEST001_DEL_{TEST_UUID}");
    assert!(legacy_number.chars().count() > MAX_EMPLOYEE_NUMBER_CHARS);

    let normalized = normalize_employee_number_for_import(&legacy_number, true, 0).unwrap();

    assert_eq!(normalized, "EMPTEST001");
}

#[test]
fn active_employee_number_is_not_rewritten() {
    let number = format!("EMPTEST001_DEL_{TEST_UUID}");
    let error = normalize_employee_number_for_import(&number, false, 3).unwrap_err();

    assert!(matches!(
        error,
        AppError::BadRequest(message)
            if message.contains("employees[3].employee_number")
                && message.contains("50-character limit")
    ));
}

#[test]
fn invalid_legacy_suffix_is_rejected_with_field_context() {
    let number = format!("{}_DEL_not-a-uuid", "E".repeat(MAX_EMPLOYEE_NUMBER_CHARS));
    let error = normalize_employee_number_for_import(&number, true, 7).unwrap_err();

    assert!(matches!(
        error,
        AppError::BadRequest(message)
            if message.contains("employees[7].employee_number")
                && message.contains("50-character limit")
    ));
}

#[test]
fn employee_number_limit_counts_characters_not_bytes() {
    let number = "员".repeat(MAX_EMPLOYEE_NUMBER_CHARS);

    assert_eq!(
        normalize_employee_number_for_import(&number, false, 0).unwrap(),
        number
    );
}

#[test]
fn only_active_non_deleted_employees_with_email_get_accounts() {
    assert_eq!(
        importable_employee_email(Some(" employee@example.com "), Some(true), false, false),
        Some("employee@example.com")
    );
    assert_eq!(
        importable_employee_email(Some("employee@example.com"), Some(false), false, false),
        None
    );
    assert_eq!(
        importable_employee_email(Some("employee@example.com"), Some(true), true, false),
        None
    );
    assert_eq!(
        importable_employee_email(Some("employee@example.com"), Some(true), false, true),
        None
    );
    assert_eq!(
        importable_employee_email(Some("  "), None, false, false),
        None
    );
    assert_eq!(importable_employee_email(None, None, false, false), None);
}

/// The two CHECK-constrained columns the archive can name. Anything outside
/// these lists reaches the database as a 23514 the admin cannot act on, so
/// the importer has to recognise the whole permitted set and nothing else.
#[test]
fn only_the_documented_geofence_modes_and_attendance_methods_are_accepted() {
    for mode in ["none", "warn", "enforce"] {
        assert_eq!(sanitize_choice(mode, &GEOFENCE_MODES), Some(mode));
    }
    for rejected in ["lockdown", "None", "enforce ", "", "warn,enforce"] {
        assert_eq!(sanitize_choice(rejected, &GEOFENCE_MODES), None);
    }

    for method in ["qr_code", "face_id", "qr_and_face_id"] {
        assert_eq!(sanitize_choice(method, &ATTENDANCE_METHODS), Some(method));
    }
    for rejected in ["qr", "faceid", "FACE_ID", ""] {
        assert_eq!(sanitize_choice(rejected, &ATTENDANCE_METHODS), None);
    }
}

#[test]
fn an_id_outside_the_archive_is_rejected_rather_than_passed_through() {
    let archived = Uuid::new_v4();
    let minted = Uuid::new_v4();
    let foreign = Uuid::new_v4();
    let remap = HashMap::from([(archived, minted)]);

    assert_eq!(
        remap_id(&remap, archived, "employee_allowances.employee_id").unwrap(),
        minted
    );

    let error = remap_id(&remap, foreign, "employee_allowances.employee_id").unwrap_err();
    assert!(
        matches!(
            error,
            AppError::BadRequest(message)
                if message.contains("employee_allowances.employee_id")
                    && message.contains(&foreign.to_string())
        ),
        "an unmapped id must be reported, never returned as itself"
    );
}

#[test]
fn a_blob_that_travelled_with_the_archive_is_relinked_to_a_generated_name() {
    let archive = HashMap::from([("/api/uploads/handbook.pdf".to_owned(), String::new())]);
    let plan = files::plan_restore(&archive);

    let restored = restored_attachment_url(&plan, "/api/uploads/handbook.pdf")
        .expect("a blob that travelled with the archive keeps its link");

    assert_ne!(
        restored, "/api/uploads/handbook.pdf",
        "the archive's own name must never be persisted"
    );
    let name = restored
        .strip_prefix(upload_path::UPLOAD_URL_PREFIX)
        .expect("a restored link is served from the upload prefix");
    assert!(upload_path::sanitize_stored_name(name).is_ok());
}

#[test]
fn an_external_link_survives_a_restore_and_everything_else_is_cleared() {
    let plan = files::plan_restore(&HashMap::new());

    assert_eq!(
        restored_attachment_url(&plan, "https://example.com/handbook.pdf").as_deref(),
        Some("https://example.com/handbook.pdf")
    );

    for cleared in [
        // Uploads share one flat directory, so a link with no blob behind it
        // would resolve to another tenant's file.
        "/api/uploads/absent.pdf",
        "/api/uploads/../../app/.env",
        "/api/uploads//etc/ssl/private/key.pem",
        "/uploads/handbook.pdf",
        "javascript:alert(1)",
        "",
    ] {
        assert!(
            restored_attachment_url(&plan, cleared).is_none(),
            "{cleared:?} must not survive a restore"
        );
    }
}

#[test]
fn a_cleared_link_reports_which_of_the_three_reasons_applies() {
    let archive = HashMap::from([("/api/uploads/../../app/.env".to_owned(), String::new())]);
    let plan = files::plan_restore(&archive);

    assert!(
        dropped_link_reason(&plan, "/api/uploads/../../app/.env")
            .contains("unsupported file extension")
    );
    assert!(
        dropped_link_reason(&plan, "/api/uploads/absent.pdf")
            .contains("not included in this backup")
    );
    assert!(dropped_link_reason(&plan, "javascript:alert(1)").contains("neither an uploaded file"));
}

/// End-to-end proof of the restore half of the traversal defect: the four
/// shapes a `file_url` can arrive in, and what each one is worth after a
/// restore. The genuine attachment is re-linked and its blob written under a
/// name the server chose; the traversal payload is dropped; the external link
/// is left alone; the link with no blob behind it is cleared rather than
/// pointed into the shared uploads directory.
///
/// It also pins the ordering: the archive path is rewritten *before* the
/// insert, so migration 1014's CHECK is never the thing that catches it.
#[tokio::test]
async fn a_restore_writes_files_under_generated_names_and_stores_no_archive_path() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let source_company = seed_company(&pool).await;
    let importing_user = seed_user(&pool, source_company, "admin").await;
    let b64 = base64::engine::general_purpose::STANDARD;

    let mut backup = crate::services::backup_service::export_company(&pool, source_company)
        .await
        .expect("export source company");
    backup.company.name = format!("Restored-{}", Uuid::new_v4());

    backup
        .documents
        .push(document_export("Genuine", "/api/uploads/handbook.pdf"));
    backup
        .documents
        .push(document_export("Traversal", "/api/uploads/../../app/.env"));
    backup.documents.push(document_export(
        "External",
        "https://example.com/handbook.pdf",
    ));
    backup
        .documents
        .push(document_export("Orphaned", "/api/uploads/absent.pdf"));
    backup.files.insert(
        "/api/uploads/handbook.pdf".to_owned(),
        b64.encode(b"%PDF-1.4\nhandbook"),
    );
    backup.files.insert(
        "/api/uploads/../../app/.env".to_owned(),
        b64.encode(b"SECRET=1"),
    );

    let result = import_company(&pool, backup, None, importing_user, None)
        .await
        .expect("a restore must not fail on hostile attachment urls");

    let stored: HashMap<String, String> =
        sqlx::query_as("SELECT title, file_url FROM documents WHERE company_id = $1")
            .bind(result.new_company_id)
            .fetch_all(&pool)
            .await
            .expect("read restored documents")
            .into_iter()
            .collect();

    let genuine = stored.get("Genuine").expect("genuine document restored");
    assert_ne!(genuine, "/api/uploads/handbook.pdf");
    let name = genuine
        .strip_prefix(upload_path::UPLOAD_URL_PREFIX)
        .expect("restored link is served from the upload prefix");
    let path = upload_path::stored_path(name).expect("generated name is safe");
    assert_eq!(
        tokio::fs::read(&path).await.expect("restored blob on disk"),
        b"%PDF-1.4\nhandbook",
        "the blob must land under the name the server chose"
    );
    let _ = tokio::fs::remove_file(&path).await;

    assert_eq!(stored.get("Traversal").map(String::as_str), Some(""));
    assert_eq!(stored.get("Orphaned").map(String::as_str), Some(""));
    assert_eq!(
        stored.get("External").map(String::as_str),
        Some("https://example.com/handbook.pdf")
    );

    // Every loss is named. A link that disappears without a word is the
    // silent-failure class this pass exists to avoid.
    for expected in ["Traversal", "Orphaned", "../../app/.env"] {
        assert!(
            result.warnings.iter().any(|w| w.contains(expected)),
            "no warning mentioned {expected}: {:?}",
            result.warnings
        );
    }
}

#[tokio::test]
async fn provisioning_creates_and_then_relinks_an_employee_account() {
    let Some(pool) = crate::tests::support::skip_if_no_db().await else {
        return;
    };
    let company_id = crate::tests::support::seed_company(&pool).await;
    let employee_id = crate::tests::support::seed_employee(&pool, company_id, None, 500_000).await;
    let email = format!("import-{}@example.invalid", Uuid::new_v4());
    let mut conn = pool.acquire().await.expect("acquire connection");

    let created = provision_imported_employee_account_with_hash(
        &mut conn,
        employee_id,
        company_id,
        "Imported Employee",
        &email,
        None,
    )
    .await
    .expect("create imported account");
    assert_eq!(created, AccountImportOutcome::Created);

    let account_id = users::find_by_email(&mut *conn, &email)
        .await
        .expect("find account")
        .expect("account exists")
        .id;
    let account = users::get_by_id(&mut *conn, account_id)
        .await
        .expect("load account")
        .expect("account exists");
    assert_eq!(account.employee_id, Some(employee_id));
    assert!(account.must_change_password);
    assert!(
        user_companies::user_has_company(&mut *conn, account_id, company_id)
            .await
            .expect("company membership")
    );

    let replacement_employee_id =
        crate::tests::support::seed_employee(&pool, company_id, None, 500_000).await;
    let linked = provision_imported_employee_account_with_hash(
        &mut conn,
        replacement_employee_id,
        company_id,
        "Imported Employee",
        &email,
        None,
    )
    .await
    .expect("relink imported account");
    assert_eq!(linked, AccountImportOutcome::LinkedExisting);

    let account = users::get_by_id(&mut *conn, account_id)
        .await
        .expect("reload account")
        .expect("account still exists");
    assert_eq!(account.employee_id, Some(replacement_employee_id));
}

/// The whole point of the fail-closed remap: an archive that names an
/// employee it does not contain is refused, so nothing lands in the tenant
/// that employee belongs to.
///
/// `employee_allowances` has no writer in the system other than this
/// importer, and `recurring_allowance_totals` selects on `employee_id`
/// alone, so a row accepted here would be paid by the victim's next run.
#[tokio::test]
async fn a_forged_allowance_naming_another_tenant_is_refused() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let source_company = seed_company(&pool).await;
    seed_employee(&pool, source_company, None, 500_000).await;
    let victim_company = seed_company(&pool).await;
    let victim_employee = seed_employee(&pool, victim_company, None, 400_000).await;
    let importing_user = seed_user(&pool, source_company, "admin").await;

    let mut backup = crate::services::backup_service::export_company(&pool, source_company)
        .await
        .expect("export source company");
    let archive_name = format!("Forged-{}", Uuid::new_v4());
    backup.company.name = archive_name.clone();
    backup
        .employee_allowances
        .push(forged_allowance(victim_employee));

    let error = import_company(&pool, backup, None, importing_user, None)
        .await
        .expect_err("a forged reference must not restore");
    assert!(
        matches!(
            &error,
            AppError::BadRequest(message)
                if message.contains("employee_allowances.employee_id")
                    && message.contains(&victim_employee.to_string())
        ),
        "the rejection must name the field and the offending id, got: {error:?}"
    );

    assert_eq!(
        count_allowances_for_employee(&pool, victim_employee).await,
        0,
        "the victim tenant must not gain a payable allowance line"
    );
    let restored: i64 = sqlx::query_scalar("SELECT count(*) FROM companies WHERE name = $1")
        .bind(&archive_name)
        .fetch_one(&pool)
        .await
        .expect("count restored companies");
    assert_eq!(restored, 0, "the partial restore must roll back entirely");
}

/// Fail-closed must not cost genuine restores anything. Every export read is
/// company-scoped and unfiltered, so a real archive resolves every reference
/// through the strict map.
#[tokio::test]
async fn an_unmodified_archive_still_restores_completely() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let source_company = seed_company(&pool).await;
    let group_id = seed_payroll_group(&pool, source_company).await;
    let employee_id = seed_employee(&pool, source_company, Some(group_id), 500_000).await;
    let importing_user = seed_user(&pool, source_company, "admin").await;

    sqlx::query(
        r#"INSERT INTO employee_allowances
              (employee_id, company_id, category, name, amount, is_recurring, effective_from, is_active)
           VALUES ($1, $2, 'earning', 'Travel allowance', 30000, TRUE, '2020-01-01', TRUE)"#,
    )
    .bind(employee_id)
    .bind(source_company)
    .execute(&pool)
    .await
    .expect("seed allowance");
    sqlx::query(
        r#"INSERT INTO salary_history (employee_id, company_id, old_salary, new_salary, effective_date)
           VALUES ($1, $2, 0, 500000, '2020-01-01')"#,
    )
    .bind(employee_id)
    .bind(source_company)
    .execute(&pool)
    .await
    .expect("seed salary history");
    sqlx::query(
        r#"INSERT INTO tp3_records (employee_id, company_id, tax_year, previous_income_ytd)
           VALUES ($1, $2, 2024, 120000)"#,
    )
    .bind(employee_id)
    .bind(source_company)
    .execute(&pool)
    .await
    .expect("seed tp3 record");

    let mut backup = crate::services::backup_service::export_company(&pool, source_company)
        .await
        .expect("export source company");
    backup.company.name = format!("Restored-{}", Uuid::new_v4());

    let result = import_company(&pool, backup, None, importing_user, None)
        .await
        .expect("a genuine archive must still restore");

    for table in [
        "payroll_groups",
        "employees",
        "employee_allowances",
        "salary_history",
        "tp3_records",
    ] {
        assert_eq!(
            result.records_imported.get(table).copied(),
            Some(1),
            "{table} should have restored one row"
        );
    }

    for table in ["employee_allowances", "salary_history", "tp3_records"] {
        let statement = format!("SELECT count(*) FROM {table} WHERE company_id = $1");
        let restored: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(statement))
            .bind(result.new_company_id)
            .fetch_one(&pool)
            .await
            .expect("count restored child rows");
        assert_eq!(restored, 1, "{table} should be anchored to the new tenant");
    }

    assert_eq!(
        count_allowances_for_employee(&pool, employee_id).await,
        1,
        "the source tenant's own row must be untouched"
    );
}

/// The overwrite path clears the target first. A forged reference must still
/// be refused *after* that delete, and the target's data must come back
/// because the whole restore is one transaction.
#[tokio::test]
async fn an_overwrite_restore_rolls_back_the_target_wipe_when_a_reference_is_forged() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let source_company = seed_company(&pool).await;
    seed_employee(&pool, source_company, None, 500_000).await;
    let target_company = seed_company(&pool).await;
    let target_employee = seed_employee(&pool, target_company, None, 400_000).await;
    let importing_user = seed_user(&pool, source_company, "admin").await;

    sqlx::query(
        r#"INSERT INTO employee_allowances
              (employee_id, company_id, category, name, amount, is_recurring, effective_from, is_active)
           VALUES ($1, $2, 'earning', 'Existing allowance', 10000, TRUE, '2020-01-01', TRUE)"#,
    )
    .bind(target_employee)
    .bind(target_company)
    .execute(&pool)
    .await
    .expect("seed target allowance");

    let mut backup = crate::services::backup_service::export_company(&pool, source_company)
        .await
        .expect("export source company");
    backup
        .employee_allowances
        .push(forged_allowance(target_employee));

    let error = import_company(&pool, backup, Some(target_company), importing_user, None)
        .await
        .expect_err("a forged reference must not restore");
    assert!(
        matches!(&error, AppError::BadRequest(message)
            if message.contains("employee_allowances.employee_id")),
        "unexpected error: {error:?}"
    );

    let surviving_employees: i64 =
        sqlx::query_scalar("SELECT count(*) FROM employees WHERE company_id = $1")
            .bind(target_company)
            .fetch_one(&pool)
            .await
            .expect("count target employees");
    assert_eq!(surviving_employees, 1, "the target wipe must roll back");
    assert_eq!(
        count_allowances_for_employee(&pool, target_employee).await,
        1,
        "the target keeps its own allowance and gains no forged one"
    );
}

/// The database backstop from migration 1009, pinned independently of the
/// importer: pairing an employee with a company that does not own them is a
/// foreign-key violation, not a stored row.
#[tokio::test]
async fn the_composite_foreign_key_refuses_a_cross_tenant_allowance() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let owning_company = seed_company(&pool).await;
    let employee_id = seed_employee(&pool, owning_company, None, 500_000).await;
    let other_company = seed_company(&pool).await;

    let error = sqlx::query(
        r#"INSERT INTO employee_allowances
              (employee_id, company_id, category, name, amount, effective_from)
           VALUES ($1, $2, 'earning', 'Cross-tenant', 100, '2020-01-01')"#,
    )
    .bind(employee_id)
    .bind(other_company)
    .execute(&pool)
    .await
    .expect_err("employees(id, company_id) must reject a mismatched tenant");

    assert!(
        matches!(&error, sqlx::Error::Database(db) if db.code().as_deref() == Some("23503")),
        "expected a foreign-key violation, got: {error:?}"
    );
}
