use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::merit::{
    CreateMeritItemRequest, MeritEntryView, MeritItem, MeritItemRemoval, MeritMonth, MeritScore,
    MeritTemplateUpsert, RecordMeritEntryRequest, UpdateMeritItemRequest,
};
use crate::repositories::{merit_entries, merit_items};
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::merit_catalog::HOTEL_SHEET;

const ITEM_ENTITY: &str = "merit_item";
const ENTRY_ENTITY: &str = "merit_entry";
pub const BASE_SCORE: i64 = 100;

pub fn band_for_score(score: i64) -> &'static str {
    if score >= 95 {
        "excellent"
    } else if score >= 85 {
        "very_good"
    } else if score >= 75 {
        "good"
    } else if score >= 60 {
        "satisfactory"
    } else {
        "needs_improvement"
    }
}

pub fn month_bounds(month: &str) -> AppResult<(Date, Date)> {
    if month.len() != 7 || month.as_bytes().get(4) != Some(&b'-') {
        return Err(AppError::Validation("Month must be YYYY-MM".into()));
    }
    let year: i32 = month[..4]
        .parse()
        .map_err(|_| AppError::Validation("Month must be YYYY-MM".into()))?;
    let mon: u32 = month[5..]
        .parse()
        .map_err(|_| AppError::Validation("Month must be YYYY-MM".into()))?;
    let start = crate::core::datetime::ymd(year, mon, 1)
        .ok_or_else(|| AppError::Validation("Month must be YYYY-MM".into()))?;
    let end = if mon == 12 {
        crate::core::datetime::ymd(year + 1, 1, 1)
    } else {
        crate::core::datetime::ymd(year, mon + 1, 1)
    }
    .ok_or_else(|| AppError::Validation("Month is out of range".into()))?;
    Ok((start, end))
}

pub fn current_month() -> String {
    let today = OffsetDateTime::now_utc().date();
    format!("{:04}-{:02}", today.year(), today.month())
}

pub async fn list_items(
    pool: &PgPool,
    company_id: Uuid,
    department: Option<&str>,
    active_only: bool,
) -> AppResult<Vec<MeritItem>> {
    merit_items::list(pool, company_id, blank_as_none(department), active_only).await
}

pub async fn create_item(
    pool: &PgPool,
    company_id: Uuid,
    req: CreateMeritItemRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<MeritItem> {
    let fields = clean_item(
        &req.department,
        &req.polarity,
        &req.name,
        &req.score_mode,
        req.points,
        req.guidance.as_deref(),
    )?;
    let sort_order = merit_items::next_sort_order(pool, company_id, &fields.department).await?;
    let item = merit_items::insert(
        pool,
        company_id,
        &fields.department,
        &fields.polarity,
        &fields.name,
        &fields.score_mode,
        fields.points,
        fields.guidance.as_deref(),
        sort_order,
    )
    .await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create",
        ITEM_ENTITY,
        Some(item.id),
        None,
        Some(serde_json::to_value(&item).unwrap_or_default()),
        Some("Merit item created"),
        audit_meta,
    )
    .await;
    Ok(item)
}

pub async fn update_item(
    pool: &PgPool,
    company_id: Uuid,
    item_id: Uuid,
    req: UpdateMeritItemRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<MeritItem> {
    let existing = merit_items::get(pool, company_id, item_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
    let fields = clean_item(
        &req.department,
        &req.polarity,
        &req.name,
        &req.score_mode,
        req.points,
        req.guidance.as_deref(),
    )?;
    let item = merit_items::update(
        pool,
        company_id,
        item_id,
        &fields.department,
        &fields.polarity,
        &fields.name,
        &fields.score_mode,
        fields.points,
        fields.guidance.as_deref(),
        req.is_active,
    )
    .await?
    .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "update",
        ITEM_ENTITY,
        Some(item.id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        Some(serde_json::to_value(&item).unwrap_or_default()),
        Some("Merit item updated"),
        audit_meta,
    )
    .await;
    Ok(item)
}

pub async fn remove_item(
    pool: &PgPool,
    company_id: Uuid,
    item_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<MeritItemRemoval> {
    let existing = merit_items::get(pool, company_id, item_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
    if merit_entries::item_has_entries(pool, company_id, item_id).await? {
        let item = merit_items::set_active(pool, company_id, item_id, false)
            .await?
            .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
        let _ = audit_service::log_action_with_metadata(
            pool,
            Some(company_id),
            Some(actor_id),
            "update",
            ITEM_ENTITY,
            Some(item.id),
            Some(serde_json::to_value(&existing).unwrap_or_default()),
            Some(serde_json::to_value(&item).unwrap_or_default()),
            Some("Merit item deactivated"),
            audit_meta,
        )
        .await;
        return Ok(MeritItemRemoval {
            deleted: false,
            deactivated: true,
        });
    }
    let rows = merit_items::delete(pool, company_id, item_id).await?;
    if rows == 0 {
        return Err(AppError::NotFound("Merit item not found".into()));
    }
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete",
        ITEM_ENTITY,
        Some(item_id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        None,
        Some("Merit item deleted"),
        audit_meta,
    )
    .await;
    Ok(MeritItemRemoval {
        deleted: true,
        deactivated: false,
    })
}

pub async fn apply_hotel_sheet(
    pool: &PgPool,
    company_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<usize> {
    let mut tx = pool.begin().await?;
    for (index, item) in HOTEL_SHEET.iter().enumerate() {
        merit_items::upsert_template(
            &mut *tx,
            company_id,
            MeritTemplateUpsert {
                template_key: item.key,
                department: item.department,
                polarity: item.polarity,
                name: item.name,
                score_mode: item.score_mode,
                points: item.points,
                guidance: item.guidance,
                sort_order: index as i32,
            },
        )
        .await?;
    }
    tx.commit().await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "apply_template",
        ITEM_ENTITY,
        None,
        None,
        Some(serde_json::json!({ "items": HOTEL_SHEET.len() })),
        Some("Hotel merit sheet applied"),
        audit_meta,
    )
    .await;
    Ok(HOTEL_SHEET.len())
}

pub async fn list_entries(
    pool: &PgPool,
    company_id: Uuid,
    month: &str,
    employee_id: Option<Uuid>,
) -> AppResult<Vec<MeritEntryView>> {
    let (start, end) = month_bounds(month)?;
    merit_entries::list_for_month(pool, company_id, start, end, employee_id).await
}

pub async fn record_entry(
    pool: &PgPool,
    company_id: Uuid,
    req: RecordMeritEntryRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<MeritEntryView> {
    let item = merit_items::get(pool, company_id, req.item_id)
        .await?
        .filter(|item| item.is_active)
        .ok_or_else(|| AppError::NotFound("Merit item not found".into()))?;
    let quantity = quantity_for(&item.score_mode, req.quantity)?;
    let points_applied = item
        .points
        .checked_mul(quantity)
        .ok_or_else(|| AppError::Validation("That quantity makes the score too large".into()))?;
    let note = clean_note(req.note.as_deref())?;
    if let Some(actor) = crate::repositories::users::get_by_id(pool, actor_id).await?
        && !actor.roles.iter().any(|r| r == "super_admin")
        && crate::repositories::users::is_employee_owned_by_user(
            pool,
            actor_id,
            req.employee_id,
            company_id,
        )
        .await?
    {
        return Err(AppError::Forbidden(
            "You cannot record a merit entry on your own employee record".into(),
        ));
    }
    let inserted = merit_entries::insert(
        pool,
        company_id,
        req.employee_id,
        req.item_id,
        req.occurred_on,
        quantity,
        points_applied,
        note.as_deref(),
        actor_id,
    )
    .await?
    .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    let view = merit_entries::get_view(pool, company_id, inserted.id)
        .await?
        .ok_or_else(|| AppError::NotFound("Merit entry not found".into()))?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create",
        ENTRY_ENTITY,
        Some(view.id),
        None,
        Some(serde_json::to_value(&view).unwrap_or_default()),
        Some("Merit entry recorded"),
        audit_meta,
    )
    .await;
    Ok(view)
}

pub async fn delete_entry(
    pool: &PgPool,
    company_id: Uuid,
    entry_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let existing = merit_entries::get_view(pool, company_id, entry_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Merit entry not found".into()))?;
    if let Some(actor) = crate::repositories::users::get_by_id(pool, actor_id).await?
        && !actor.roles.iter().any(|r| r == "super_admin")
        && crate::repositories::users::is_employee_owned_by_user(
            pool,
            actor_id,
            existing.employee_id,
            company_id,
        )
        .await?
    {
        return Err(AppError::Forbidden(
            "You cannot delete a merit entry on your own employee record".into(),
        ));
    }
    let rows = merit_entries::delete(pool, company_id, entry_id).await?;
    if rows == 0 {
        return Err(AppError::NotFound("Merit entry not found".into()));
    }
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete",
        ENTRY_ENTITY,
        Some(entry_id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        None,
        Some("Merit entry deleted"),
        audit_meta,
    )
    .await;
    Ok(())
}

pub async fn month_summary(
    pool: &PgPool,
    company_id: Uuid,
    month: &str,
    department: Option<&str>,
) -> AppResult<MeritMonth> {
    let (start, end) = month_bounds(month)?;
    let totals =
        merit_entries::month_totals(pool, company_id, start, end, blank_as_none(department))
            .await?;
    let rows = totals
        .into_iter()
        .map(|row| {
            let score = BASE_SCORE + row.merit_points + row.demerit_points;
            MeritScore {
                employee_id: row.employee_id,
                employee_number: row.employee_number,
                full_name: row.full_name,
                department: row.department,
                merit_points: row.merit_points,
                demerit_points: row.demerit_points,
                score,
                band: band_for_score(score).to_string(),
            }
        })
        .collect();
    Ok(MeritMonth {
        month: month.to_string(),
        base_score: BASE_SCORE,
        rows,
    })
}

struct CleanItem {
    department: String,
    polarity: String,
    name: String,
    score_mode: String,
    points: i32,
    guidance: Option<String>,
}

fn clean_item(
    department: &str,
    polarity: &str,
    name: &str,
    score_mode: &str,
    points: i32,
    guidance: Option<&str>,
) -> AppResult<CleanItem> {
    let department = department.trim();
    let name = name.trim();
    if department.is_empty() || department.len() > 100 {
        return Err(AppError::Validation(
            "Department must be 1–100 characters".into(),
        ));
    }
    if name.is_empty() || name.len() > 400 {
        return Err(AppError::Validation(
            "Item name must be 1–400 characters".into(),
        ));
    }
    let polarity = polarity.trim();
    let score_mode = score_mode.trim();
    let points_ok = matches!(
        (polarity, score_mode, points),
        ("merit", "fixed", 1..=50)
            | ("demerit", "fixed", -50..=-1)
            | ("demerit", "per_minute", -60..=-1)
    );
    if !points_ok {
        return Err(AppError::Validation(
            "Points do not match the item type. Merits are +1 to +50. Demerits are -1 to -50, or -1 to -60 per minute.".into(),
        ));
    }
    Ok(CleanItem {
        department: department.to_string(),
        polarity: polarity.to_string(),
        name: name.to_string(),
        score_mode: score_mode.to_string(),
        points,
        guidance: clean_guidance(guidance)?,
    })
}

fn clean_guidance(guidance: Option<&str>) -> AppResult<Option<String>> {
    let Some(guidance) = guidance else {
        return Ok(None);
    };
    let guidance = guidance.trim();
    if guidance.is_empty() {
        return Ok(None);
    }
    if guidance.len() > 300 {
        return Err(AppError::Validation(
            "Item note must be 300 characters or fewer".into(),
        ));
    }
    Ok(Some(guidance.to_string()))
}

fn clean_note(note: Option<&str>) -> AppResult<Option<String>> {
    let Some(note) = note else {
        return Ok(None);
    };
    let note = note.trim();
    if note.is_empty() {
        return Ok(None);
    }
    if note.len() > 500 {
        return Err(AppError::Validation(
            "Note must be 500 characters or fewer".into(),
        ));
    }
    Ok(Some(note.to_string()))
}

fn quantity_for(score_mode: &str, requested: Option<i32>) -> AppResult<i32> {
    let quantity = requested.unwrap_or(1);
    let max = if score_mode == "per_minute" { 1440 } else { 99 };
    if (1..=max).contains(&quantity) {
        Ok(quantity)
    } else {
        Err(AppError::Validation(format!(
            "Quantity must be between 1 and {max}"
        )))
    }
}

fn blank_as_none(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::band_for_score;

    #[test]
    fn bands_follow_the_printed_scale_and_stay_open_at_both_ends() {
        assert_eq!(band_for_score(120), "excellent");
        assert_eq!(band_for_score(100), "excellent");
        assert_eq!(band_for_score(95), "excellent");
        assert_eq!(band_for_score(94), "very_good");
        assert_eq!(band_for_score(85), "very_good");
        assert_eq!(band_for_score(84), "good");
        assert_eq!(band_for_score(75), "good");
        assert_eq!(band_for_score(74), "satisfactory");
        assert_eq!(band_for_score(60), "satisfactory");
        assert_eq!(band_for_score(59), "needs_improvement");
        assert_eq!(band_for_score(0), "needs_improvement");
        assert_eq!(band_for_score(-4), "needs_improvement");
    }
}
