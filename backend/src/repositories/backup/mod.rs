//! Data access for whole-company backup export/import. Unlike the per-table
//! modules this is a use-case module (like `clock`): it spans every company-owned
//! table, reading/writing the bespoke `*Export` projections in `models::backup`.
//! All ID remapping, file (de)serialization, and the import transaction stay in
//! `services::backup_service`; this module only holds the SQL.

mod export;
mod import;

pub use export::*;
pub use import::*;
