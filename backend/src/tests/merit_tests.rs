//! Mata Merit scoring: the printed sheet, monthly base of 100, and tenant scope.

use crate::core::error::AppError;
use crate::models::merit::RecordMeritEntryRequest;
use crate::services::merit_catalog::HOTEL_SHEET;
use crate::services::merit_service;
use crate::tests::support::{seed_company, seed_employee, seed_user, skip_if_no_db};

#[tokio::test]
async fn hotel_sheet_scores_a_month_from_one_hundred_and_reloads_in_place() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let actor = seed_user(&pool, company_id, "manager").await;
    let employee_id = seed_employee(&pool, company_id, None, 400_000).await;
    sqlx::query("UPDATE employees SET department = 'Housekeeping' WHERE id = $1")
        .bind(employee_id)
        .execute(&pool)
        .await
        .expect("set department");

    let loaded = merit_service::apply_hotel_sheet(&pool, company_id, actor, None)
        .await
        .expect("load the sheet");
    assert_eq!(loaded, HOTEL_SHEET.len());
    let again = merit_service::apply_hotel_sheet(&pool, company_id, actor, None)
        .await
        .expect("reload the sheet");
    assert_eq!(again, HOTEL_SHEET.len());

    let items = merit_service::list_items(&pool, company_id, None, true)
        .await
        .expect("list items");
    assert_eq!(items.len(), HOTEL_SHEET.len());

    let thorough = items
        .iter()
        .find(|item| item.template_key.as_deref() == Some("hk.m.01"))
        .expect("housekeeping merit");
    let late = items
        .iter()
        .find(|item| item.template_key.as_deref() == Some("hk.d.late"))
        .expect("per-minute late item");
    let blood = items
        .iter()
        .find(|item| item.template_key.as_deref() == Some("hk.d.02"))
        .expect("fixed demerit");
    let day = crate::core::datetime::ymd(2026, 11, 2).unwrap();

    for (item_id, quantity) in [(thorough.id, 1), (late.id, 4), (blood.id, 1)] {
        merit_service::record_entry(
            &pool,
            company_id,
            RecordMeritEntryRequest {
                employee_id,
                item_id,
                occurred_on: day,
                quantity: Some(quantity),
                note: None,
            },
            actor,
            false,
            None,
        )
        .await
        .expect("record mark");
    }

    let summary =
        merit_service::month_summary(&pool, company_id, "2026-11", Some("Housekeeping"), false)
            .await
            .expect("summarise");
    let row = summary
        .rows
        .iter()
        .find(|row| row.employee_id == employee_id)
        .expect("employee row");
    // 100 + 2 merit − 4 minutes − 3 demerit.
    assert_eq!(row.score, 95);
    assert_eq!(row.band, "excellent");
    assert_eq!(row.merit_points, 2);
    assert_eq!(row.demerit_points, -7);

    let other_month =
        merit_service::month_summary(&pool, company_id, "2026-10", Some("Housekeeping"), false)
            .await
            .expect("empty month");
    let october = other_month
        .rows
        .iter()
        .find(|row| row.employee_id == employee_id)
        .expect("employee still listed");
    assert_eq!(october.score, 100);
    assert_eq!(october.band, "excellent");
}

#[tokio::test]
async fn another_company_cannot_read_or_record_marks() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let actor = seed_user(&pool, company_id, "admin").await;
    let employee_id = seed_employee(&pool, company_id, None, 400_000).await;
    merit_service::apply_hotel_sheet(&pool, company_id, actor, None)
        .await
        .expect("load sheet");
    let items = merit_service::list_items(&pool, company_id, None, true)
        .await
        .expect("items");
    let item_id = items[0].id;

    let outsider = seed_company(&pool).await;
    let outsider_actor = seed_user(&pool, outsider, "manager").await;
    assert!(
        merit_service::list_items(&pool, outsider, None, true)
            .await
            .expect("outsider catalog")
            .is_empty()
    );

    let recorded = merit_service::record_entry(
        &pool,
        outsider,
        RecordMeritEntryRequest {
            employee_id,
            item_id,
            occurred_on: crate::core::datetime::ymd(2026, 11, 3).unwrap(),
            quantity: Some(1),
            note: None,
        },
        outsider_actor,
        false,
        None,
    )
    .await;
    assert!(
        matches!(recorded, Err(AppError::NotFound(_))),
        "cross-company recording must fail, got {recorded:?}"
    );

    let summary = merit_service::month_summary(&pool, company_id, "2026-11", None, false)
        .await
        .expect("owner summary");
    let row = summary
        .rows
        .iter()
        .find(|row| row.employee_id == employee_id)
        .expect("owner employee");
    assert_eq!(row.score, 100);
}

#[tokio::test]
async fn an_inactive_item_cannot_be_recorded() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let actor = seed_user(&pool, company_id, "admin").await;
    let employee_id = seed_employee(&pool, company_id, None, 400_000).await;
    let item = merit_service::create_item(
        &pool,
        company_id,
        crate::models::merit::CreateMeritItemRequest {
            department: "Kitchen".into(),
            polarity: "demerit".into(),
            name: "Left the station".into(),
            score_mode: "fixed".into(),
            points: -2,
            guidance: None,
        },
        actor,
        None,
    )
    .await
    .expect("custom item");
    merit_service::record_entry(
        &pool,
        company_id,
        RecordMeritEntryRequest {
            employee_id,
            item_id: item.id,
            occurred_on: crate::core::datetime::ymd(2026, 11, 4).unwrap(),
            quantity: None,
            note: Some("  ".into()),
        },
        actor,
        false,
        None,
    )
    .await
    .expect("first mark");

    let removal = merit_service::remove_item(&pool, company_id, item.id, actor, None)
        .await
        .expect("deactivate");
    assert!(removal.deactivated);
    assert!(!removal.deleted);

    let again = merit_service::record_entry(
        &pool,
        company_id,
        RecordMeritEntryRequest {
            employee_id,
            item_id: item.id,
            occurred_on: crate::core::datetime::ymd(2026, 11, 5).unwrap(),
            quantity: Some(1),
            note: None,
        },
        actor,
        false,
        None,
    )
    .await;
    assert!(matches!(again, Err(AppError::NotFound(_))));
}
