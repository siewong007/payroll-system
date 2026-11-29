//! Archived people disappear from the directory for manager and below.
//!
//! Admin and super admin still see the row. The login stays closed, and
//! `deleted_at` stays null so payroll history keeps its employee.

use uuid::Uuid;

use crate::core::error::AppError;
use crate::repositories::users;
use crate::services::employee_service;
use crate::tests::support::{seed_company, seed_employee, seed_user, skip_if_no_db};

#[tokio::test]
async fn archive_hides_the_person_from_managers_and_blocks_login() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;
    let employee_id = seed_employee(&pool, company_id, None, 500_000).await;
    let user_id = Uuid::new_v4();
    let email = format!("leaver-{}@example.invalid", &user_id.to_string()[..8]);
    sqlx::query(
        r#"INSERT INTO users (id, email, password_hash, full_name, roles, company_id, employee_id)
           VALUES ($1, $2, 'x', 'Leaver', ARRAY['employee']::VARCHAR(50)[], $3, $4)"#,
    )
    .bind(user_id)
    .bind(&email)
    .bind(company_id)
    .bind(employee_id)
    .execute(&pool)
    .await
    .expect("insert linked login");

    let denied = employee_service::archive_employee(
        &pool,
        employee_id,
        company_id,
        admin_id,
        &["manager".to_string()],
        None,
    )
    .await;
    assert!(
        matches!(denied, Err(AppError::Forbidden(_))),
        "a manager must not archive anyone, got {denied:?}"
    );

    let archived = employee_service::archive_employee(
        &pool,
        employee_id,
        company_id,
        admin_id,
        &["admin".to_string()],
        None,
    )
    .await
    .expect("admin archives the leaver");
    assert!(archived.archived_at.is_some());
    assert_eq!(archived.is_active, Some(false));
    assert!(archived.date_resigned.is_some());
    assert!(archived.deleted_at.is_none());

    let (hidden, hidden_total) =
        employee_service::list_employees(&pool, company_id, None, None, None, 50, 0, true)
            .await
            .expect("hidden list");
    assert_eq!(hidden_total, 0);
    assert!(hidden.iter().all(|row| row.id != employee_id));

    let missing =
        employee_service::get_visible_employee(&pool, employee_id, company_id, true).await;
    assert!(matches!(missing, Err(AppError::NotFound(_))));

    let (visible, visible_total) =
        employee_service::list_employees(&pool, company_id, None, None, None, 50, 0, false)
            .await
            .expect("admin list");
    assert_eq!(visible_total, 1);
    assert_eq!(visible[0].id, employee_id);
    assert!(visible[0].archived_at.is_some());

    let login = users::find_active_by_email(&pool, &email)
        .await
        .expect("login lookup");
    assert!(login.is_none());

    let restored = employee_service::unarchive_employee(
        &pool,
        employee_id,
        company_id,
        admin_id,
        &["super_admin".to_string()],
        None,
    )
    .await
    .expect("restore");
    assert!(restored.archived_at.is_none());
    assert_eq!(restored.is_active, Some(false));

    let (shown, shown_total) =
        employee_service::list_employees(&pool, company_id, None, None, None, 50, 0, true)
            .await
            .expect("list after restore");
    assert_eq!(shown_total, 1);
    assert_eq!(shown[0].id, employee_id);

    let still_closed = users::find_active_by_email(&pool, &email)
        .await
        .expect("login stays off");
    assert!(still_closed.is_none());
}
