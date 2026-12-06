use axum::{
    Router,
    routing::{delete, get, post, put},
};

use crate::core::app_state::AppState;
use crate::handlers::merit;

pub(super) fn export_routes() -> Router<AppState> {
    Router::new().route("/merit/export", get(merit::export_csv))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/merit/items",
            get(merit::list_items).post(merit::create_item),
        )
        .route(
            "/merit/items/{id}",
            put(merit::update_item).delete(merit::remove_item),
        )
        .route("/merit/template", post(merit::apply_template))
        .route(
            "/merit/entries",
            get(merit::list_entries).post(merit::record_entry),
        )
        .route("/merit/entries/bulk", post(merit::bulk_record_entries))
        .route("/merit/entries/{id}", delete(merit::delete_entry))
        .route("/merit/summary", get(merit::summary))
        .route("/merit/late-suggestions", get(merit::late_suggestions))
}
