//! Bulk employee import service.
//!
//! Split by workflow to keep parsing, validation, confirmation, and template
//! generation navigable while preserving the old public API.

mod confirm;
mod parsing;
pub(crate) use parsing::validate_xlsx_archive;
mod template;
mod validation;
mod values;
#[cfg(test)]
pub(crate) use values::parse_money_to_sen;

pub(crate) use confirm::confirm_import_inner_fenced;
pub use confirm::{confirm_import, take_import_credentials_csv};
pub use parsing::{parse_csv, parse_xlsx};
pub use template::{generate_template_csv, generate_template_xlsx};
pub use validation::validate_file;
