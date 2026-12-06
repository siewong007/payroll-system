//! Stage workbook definitions in memory so preview and publication resolve the same roster.
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use time::Time;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::shift::{RosterSetting, RosterSettingChange, ShiftDayMode, ShiftTemplate};
use crate::repositories::shift_templates::{self, TemplateValues};
use crate::services::audit_service::{self, AuditRequestMeta};

pub(super) struct SettingsPlan {
    pub templates: Vec<ShiftTemplate>,
    edits: Vec<(Option<ShiftTemplate>, ShiftTemplate)>,
}

impl SettingsPlan {
    pub fn changes(&self) -> Vec<RosterSettingChange> {
        self.edits
            .iter()
            .map(|(before, after)| RosterSettingChange {
                name: after.name.clone(),
                mode: if after.is_open {
                    ShiftDayMode::Open
                } else {
                    ShiftDayMode::Work
                },
                start_time: (!after.is_open).then_some(after.start_time),
                end_time: (!after.is_open).then_some(after.end_time),
                grace_minutes: (!after.is_open).then_some(after.grace_minutes),
                created: before.is_none(),
            })
            .collect()
    }

    pub async fn save(
        &self,
        conn: &mut PgConnection,
        actor: Uuid,
        meta: Option<&AuditRequestMeta>,
    ) -> AppResult<()> {
        for (before, after) in &self.edits {
            let values = TemplateValues {
                name: &after.name,
                start: after.start_time,
                end: after.end_time,
                grace: after.grace_minutes,
                unpaid_break_minutes: after.unpaid_break_minutes,
                is_open: after.is_open,
            };
            let (action, saved) = if before.is_some() {
                let saved =
                    shift_templates::update(&mut *conn, after.company_id, after.id, &values)
                        .await?
                        .ok_or_else(|| {
                            AppError::Conflict(
                                "Shift settings changed. Preview the workbook again.".into(),
                            )
                        })?;
                ("update", saved)
            } else {
                let saved =
                    shift_templates::insert(&mut *conn, after.company_id, after.id, &values)
                        .await?;
                ("create", saved)
            };
            audit_service::log_action_with_metadata(
                &mut *conn,
                Some(after.company_id),
                Some(actor),
                action,
                "shift_template",
                Some(after.id),
                before.as_ref().map(|t| serde_json::json!(t)),
                Some(serde_json::json!(saved)),
                Some("Imported from roster workbook"),
                meta,
            )
            .await?;
        }
        Ok(())
    }
}

pub(super) fn stage(
    company: Uuid,
    existing: &[ShiftTemplate],
    settings: &[RosterSetting],
) -> AppResult<SettingsPlan> {
    super::import::validate_settings(settings)?;
    let mut templates = existing.to_vec();
    let mut edits = Vec::new();
    for setting in settings {
        let error = |message: &str| {
            AppError::BadRequest(format!(
                "Shift settings · Row {} · {}",
                setting.row, message
            ))
        };
        let by_name = templates
            .iter()
            .position(|t| t.name.to_lowercase() == setting.name.to_lowercase());
        let index = if let Some(id) = setting.template_id {
            let pos = templates
                .iter()
                .position(|t| t.id == id)
                .ok_or_else(|| error("Unknown template ID for this company"))?;
            if by_name.is_some_and(|other| other != pos) {
                return Err(error("Shift name already in use"));
            }
            Some(pos)
        } else {
            by_name
        };
        let before = index.map(|i| templates[i].clone());
        let is_open = setting.mode == "open";
        let (start_time, end_time, grace_minutes) = if is_open {
            (Time::MIDNIGHT, Time::MIDNIGHT, 0)
        } else {
            let start = super::parse_time(setting.start_time.as_deref().unwrap_or(""))?;
            let end = super::parse_time(setting.end_time.as_deref().unwrap_or(""))?;
            let grace = setting.grace_minutes.unwrap_or(15);
            super::validate_timing(start, end, grace)?;
            (start, end, grace)
        };
        if before.as_ref().is_some_and(|t| {
            t.name == setting.name
                && t.start_time == start_time
                && t.end_time == end_time
                && t.grace_minutes == grace_minutes
                && t.is_open == is_open
        }) {
            continue;
        }
        // A new definition needs the same ID in the preview and the later publication.
        let id = before.as_ref().map(|t| t.id).unwrap_or_else(|| {
            let hash = Sha256::new()
                .chain_update(company.as_bytes())
                .chain_update(setting.name.as_bytes())
                .finalize();
            let mut bytes = [0; 16];
            bytes.copy_from_slice(&hash[..16]);
            uuid::Builder::from_custom_bytes(bytes).into_uuid()
        });
        let after = ShiftTemplate {
            id,
            company_id: company,
            name: setting.name.clone(),
            is_open,
            start_time,
            end_time,
            grace_minutes,
            unpaid_break_minutes: before.as_ref().and_then(|t| t.unpaid_break_minutes),
            created_at: before
                .as_ref()
                .map(|t| t.created_at)
                .unwrap_or(time::OffsetDateTime::UNIX_EPOCH),
            updated_at: before
                .as_ref()
                .map(|t| t.updated_at)
                .unwrap_or(time::OffsetDateTime::UNIX_EPOCH),
        };
        if let Some(i) = index {
            templates[i] = after.clone()
        } else {
            templates.push(after.clone())
        }
        edits.push((before, after));
    }
    Ok(SettingsPlan { templates, edits })
}
