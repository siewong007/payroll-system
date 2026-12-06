use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

/// Every unit of work is bounded (plan item 23):
///
/// * `acquire_timeout` caps how long a request waits for a connection before
///   it fails fast instead of piling up behind a saturated pool.
/// * `idle_timeout` / `max_lifetime` recycle connections so Postgres-side
///   bloat and restarts do not concentrate in one long-lived socket.
/// * `statement_timeout` bounds any single query — the payroll persist loop
///   holds the one-active-period index for its whole run, and an unbounded
///   query on a 0.30-vCPU host can stall every tenant behind it.
/// * `lock_timeout` keeps a blocked DDL/index wait from queueing everyone.
/// * `idle_in_transaction_session_timeout` kills leaked transactions, which
///   are otherwise invisible until the pool starves.
pub async fn create_pool(database_url: &str) -> PgPool {
    let statement_timeout_ms = 30_000;
    let lock_timeout_ms = 10_000;
    let idle_in_transaction_timeout_ms = 60_000;
    let max_connections: u32 = std::env::var("DB_MAX_CONNECTIONS")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(10)
        .clamp(4, 50);

    let options = database_url
        .parse::<PgConnectOptions>()
        .expect("Invalid DATABASE_URL")
        .statement_cache_capacity(32)
        .options([
            ("statement_timeout", &statement_timeout_ms.to_string()),
            ("lock_timeout", &lock_timeout_ms.to_string()),
            (
                "idle_in_transaction_session_timeout",
                &idle_in_transaction_timeout_ms.to_string(),
            ),
        ]);

    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .idle_timeout(Some(std::time::Duration::from_secs(300)))
        .max_lifetime(Some(std::time::Duration::from_secs(1_800)))
        .connect_with(options)
        .await
        .expect("Failed to create database pool")
}

pub async fn run_migrations(pool: &PgPool) {
    // The canonical PostgreSQL 19 baseline is 0001_schema.sql and 0002_seed.sql.
    // Versions 3, 4, and 1000–1052 are the retired chain. Production still has
    // those rows in `_sqlx_migrations`, so forward migrations iterate from
    // 1053 onward — never 0003.
    let mut migrator = sqlx::migrate!("./migrations");
    reject_unknown_migration_history(pool, &migrator).await;
    adopt_squashed_baseline_checksums(pool, &migrator).await;
    migrator.set_ignore_missing(true);
    migrator
        .run(pool)
        .await
        .expect("Failed to run database migrations");
}

/// Last migration the squashed `0001`/`0002` baseline replaced.
///
/// A database that has applied this version already has the schema those two
/// files describe. Replaying them hits `VersionMismatch`, because versions 1
/// and 2 are the retired pre-1000 chain still stored in `_sqlx_migrations`.
const LEGACY_SQUASH_TIP: i64 = 1052;

/// What to do with one embedded migration on a database that already applied
/// the pre-squash chain.
#[derive(Debug, PartialEq, Eq)]
enum BaselineChecksumAction {
    /// Fresh database, dirty row, or checksum already belongs to this file.
    Leave,
    /// Retired v1–v4 row occupies this version. Point it at the squashed file
    /// and do not execute the SQL.
    Update,
    /// Legacy schema is present but this baseline version was never recorded.
    /// Insert the applied row so SQLx does not create objects that exist.
    Insert,
}

/// `stored` is `(description, success, checksum)` when a history row exists.
fn baseline_checksum_action(
    legacy_complete: bool,
    stored: Option<(&str, bool, &[u8])>,
    embedded_description: &str,
    embedded_checksum: &[u8],
) -> BaselineChecksumAction {
    if !legacy_complete {
        return BaselineChecksumAction::Leave;
    }
    match stored {
        Some((_, false, _)) => BaselineChecksumAction::Leave,
        None => BaselineChecksumAction::Insert,
        // A matching description is not enough. Production version 1 was
        // already named `schema` while its checksum still belonged to the
        // retired file, and SQLx then aborted with VersionMismatch(1).
        Some((description, true, checksum))
            if description == embedded_description && checksum == embedded_checksum =>
        {
            BaselineChecksumAction::Leave
        }
        Some((_, true, _)) => BaselineChecksumAction::Update,
    }
}

/// Production still has the retired v1–v4 checksums plus migrations 1000–1052.
/// The squash reused versions 1 and 2 for the full schema, so a normal migrate
/// refuses to start (`VersionMismatch(1)`) and `deploy.sh` rolls back.
///
/// When 1052 succeeded, the live schema is already the squashed baseline.
/// Retarget those history rows (or insert a missing one) without replaying
/// SQL. A later boot leaves the row alone only when both the description and
/// the checksum already match this binary. CI still rejects edits to an
/// installed migration file.
async fn adopt_squashed_baseline_checksums(pool: &PgPool, migrator: &sqlx::migrate::Migrator) {
    let history_exists: bool =
        sqlx::query_scalar("SELECT to_regclass('public._sqlx_migrations') IS NOT NULL")
            .fetch_one(pool)
            .await
            .expect("Failed to inspect SQLx migration history");
    if !history_exists {
        return;
    }

    let legacy_complete: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM public._sqlx_migrations WHERE version = $1 AND success)",
    )
    .bind(LEGACY_SQUASH_TIP)
    .fetch_one(pool)
    .await
    .expect("Failed to inspect legacy migration chain");

    for migration in migrator.iter() {
        // Only the squashed files occupy versions 1 and 2. A later migration
        // with no history row must be executed, not recorded as already applied.
        if !is_squashed_baseline_version(migration.version) {
            continue;
        }
        let stored: Option<(String, bool, Vec<u8>)> = sqlx::query_as(
            "SELECT description, success, checksum FROM public._sqlx_migrations WHERE version = $1",
        )
        .bind(migration.version)
        .fetch_optional(pool)
        .await
        .expect("Failed to read migration history row");

        let action = baseline_checksum_action(
            legacy_complete,
            stored.as_ref().map(|(description, success, checksum)| {
                (description.as_str(), *success, checksum.as_slice())
            }),
            migration.description.as_ref(),
            migration.checksum.as_ref(),
        );

        match action {
            BaselineChecksumAction::Leave => {}
            BaselineChecksumAction::Update => {
                sqlx::query(
                    "UPDATE public._sqlx_migrations
                     SET checksum = $2, description = $3
                     WHERE version = $1 AND success",
                )
                .bind(migration.version)
                .bind(migration.checksum.as_ref())
                .bind(migration.description.as_ref())
                .execute(pool)
                .await
                .expect("Failed to adopt squashed baseline checksum");
                tracing::warn!(
                    version = migration.version,
                    "Adopted squashed baseline checksum over a retired migration row; schema SQL was not replayed"
                );
            }
            BaselineChecksumAction::Insert => {
                sqlx::query(
                    "INSERT INTO public._sqlx_migrations
                        (version, description, success, checksum, execution_time)
                     VALUES ($1, $2, TRUE, $3, -1)",
                )
                .bind(migration.version)
                .bind(migration.description.as_ref())
                .bind(migration.checksum.as_ref())
                .execute(pool)
                .await
                .expect("Failed to record squashed baseline as already applied");
                tracing::warn!(
                    version = migration.version,
                    "Recorded squashed baseline as already applied on a legacy database; schema SQL was not replayed"
                );
            }
        }
    }
}

/// Refuse a *divergent* history before changing the schema so a mistakenly
/// deleted migration cannot be silently accepted — while tolerating a history
/// that is strictly ahead of this build, which is what a rollback looks like
/// from the older binary's side.
async fn reject_unknown_migration_history(pool: &PgPool, migrator: &sqlx::migrate::Migrator) {
    let history_exists: bool =
        sqlx::query_scalar("SELECT to_regclass('public._sqlx_migrations') IS NOT NULL")
            .fetch_one(pool)
            .await
            .expect("Failed to inspect SQLx migration history");

    if !history_exists {
        return;
    }

    let applied_versions: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM public._sqlx_migrations ORDER BY version")
            .fetch_all(pool)
            .await
            .expect("Failed to validate SQLx migration history")
            .into_iter()
            .filter(|version| !is_retired_squash_history(*version))
            .collect();
    let embedded_versions: Vec<i64> = migrator.iter().map(|migration| migration.version).collect();
    let (ahead_versions, divergent_versions) =
        classify_unexpected_migrations(&applied_versions, &embedded_versions);

    assert!(
        divergent_versions.is_empty(),
        "Database contains migrations absent from this build: {divergent_versions:?}"
    );

    if !ahead_versions.is_empty() {
        tracing::warn!(
            versions = ?ahead_versions,
            "Database schema is AHEAD of this build (rolled-back binary?); starting anyway. \
             Requests touching columns those migrations changed may fail until the newer \
             release is redeployed or the pre-deploy dump is restored."
        );
    }
}

fn is_squashed_baseline_version(version: i64) -> bool {
    version == 1 || version == 2
}

/// Versions 3, 4, and 1000–1052 are the pre-squash history still stored on
/// databases that applied `LEGACY_SQUASH_TIP`. They are not files in this
/// binary. Once a migration above 1052 is embedded, those rows sit below the
/// new ceiling and would otherwise look like a deleted middle of the chain.
fn is_retired_squash_history(version: i64) -> bool {
    matches!(version, 3 | 4) || (1000..=LEGACY_SQUASH_TIP).contains(&version)
}

/// Split applied-but-not-embedded versions into `(ahead, divergent)`.
///
/// A version above every embedded one means the DATABASE is newer than the
/// BINARY, which is precisely a rollback: release N applied it, N failed its
/// health gate, and `deploy.sh` brought the N-1 image back. Aborting there
/// crash-loops N-1 as well (`restart: unless-stopped` + migrations at startup),
/// so *neither* image boots and the operator has no live host to work from.
/// Degraded operation beats a total outage, so those only warn.
///
/// Anything else — a version interleaved with ones this build does know — is a
/// genuinely divergent history, i.e. a migration deleted from the middle of the
/// chain. That is what the guard exists for and it still aborts, before the
/// schema is touched.
fn classify_unexpected_migrations(applied: &[i64], embedded: &[i64]) -> (Vec<i64>, Vec<i64>) {
    let ceiling = embedded.iter().copied().max().unwrap_or(i64::MIN);

    applied
        .iter()
        .copied()
        .filter(|version| !embedded.contains(version))
        .partition(|version| *version > ceiling)
}

#[cfg(test)]
mod tests {
    use super::{
        BaselineChecksumAction, baseline_checksum_action, classify_unexpected_migrations,
        is_retired_squash_history, is_squashed_baseline_version,
    };

    #[test]
    fn migration_history_allows_all_current_embedded_versions() {
        let applied = [1, 2, 3];
        let embedded = [1, 2, 3];

        let (ahead, divergent) = classify_unexpected_migrations(&applied, &embedded);
        assert!(ahead.is_empty());
        assert!(divergent.is_empty());
    }

    #[test]
    fn migration_history_flags_versions_above_embedded_ceiling_as_ahead() {
        let applied = [1, 2, 3, 9000];
        let embedded = [1, 2, 3];

        let (ahead, divergent) = classify_unexpected_migrations(&applied, &embedded);
        assert_eq!(ahead, [9000]);
        assert!(divergent.is_empty());
    }

    /// The rollback case. The N-1 binary must boot against the schema release N
    /// left behind, or the failed deployment takes the previous release down
    /// with it.
    #[test]
    fn a_version_past_the_newest_embedded_one_is_ahead_not_divergent() {
        let applied = [1, 2, 3, 4];
        let embedded = [1, 2, 3];

        let (ahead, divergent) = classify_unexpected_migrations(&applied, &embedded);
        assert_eq!(ahead, [4]);
        assert!(divergent.is_empty());
    }

    /// A gap *inside* the known range is the deleted-migration case the assert
    /// was written for, and stays fatal.
    #[test]
    fn a_version_inside_the_embedded_range_is_divergent() {
        let applied = [1, 3, 4];
        let embedded = [1, 2, 4];

        let (ahead, divergent) = classify_unexpected_migrations(&applied, &embedded);
        assert!(ahead.is_empty());
        assert_eq!(divergent, [3]);
    }

    #[test]
    fn both_classes_are_reported_separately() {
        let applied = [1, 3, 4, 5];
        let embedded = [1, 2, 4];

        let (ahead, divergent) = classify_unexpected_migrations(&applied, &embedded);
        assert_eq!(ahead, [5]);
        assert_eq!(divergent, [3]);
    }

    /// A build with no embedded migrations has no ceiling to compare against.
    /// It must not panic taking the max of an empty set.
    #[test]
    fn an_empty_embedded_set_does_not_panic() {
        let (ahead, divergent) = classify_unexpected_migrations(&[1, 2], &[]);
        assert_eq!(ahead, [1, 2]);
        assert!(divergent.is_empty());
    }

    #[test]
    fn squashed_baseline_checksums_stay_put_without_the_legacy_chain() {
        assert_eq!(
            baseline_checksum_action(false, None, "schema", b"new"),
            BaselineChecksumAction::Leave
        );
        assert_eq!(
            baseline_checksum_action(false, Some(("schema core", true, b"old")), "schema", b"new"),
            BaselineChecksumAction::Leave
        );
    }

    #[test]
    fn squashed_baseline_retargets_a_different_description_or_checksum() {
        assert_eq!(
            baseline_checksum_action(true, Some(("schema core", true, b"old")), "schema", b"new"),
            BaselineChecksumAction::Update
        );
        assert_eq!(
            baseline_checksum_action(true, Some(("schema", true, b"old")), "schema", b"new"),
            BaselineChecksumAction::Update
        );
        assert_eq!(
            baseline_checksum_action(true, Some(("schema", true, b"new")), "schema", b"new"),
            BaselineChecksumAction::Leave
        );
    }

    #[test]
    fn squashed_baseline_records_a_missing_version_and_leaves_a_dirty_row() {
        assert_eq!(
            baseline_checksum_action(true, None, "seed", b"new"),
            BaselineChecksumAction::Insert
        );
        assert_eq!(
            baseline_checksum_action(true, Some(("schema core", false, b"old")), "schema", b"new"),
            BaselineChecksumAction::Leave
        );
    }

    #[test]
    fn retired_squash_history_is_not_a_gap_under_a_later_migration() {
        let applied = [1, 2, 3, 4, 1000, 1042, 1043, 1052, 1053];
        let embedded = [1, 2, 1053];
        let visible: Vec<i64> = applied
            .into_iter()
            .filter(|version| !is_retired_squash_history(*version))
            .collect();

        let (ahead, divergent) = classify_unexpected_migrations(&visible, &embedded);
        assert!(ahead.is_empty());
        assert!(divergent.is_empty());
    }

    #[test]
    fn a_deleted_migration_after_the_squash_is_still_divergent() {
        let applied = [1, 2, 3, 1052, 1053, 1054];
        let embedded = [1, 2, 1054];
        let visible: Vec<i64> = applied
            .into_iter()
            .filter(|version| !is_retired_squash_history(*version))
            .collect();

        let (ahead, divergent) = classify_unexpected_migrations(&visible, &embedded);
        assert!(ahead.is_empty());
        assert_eq!(divergent, [1053]);
    }

    #[test]
    fn only_versions_1_and_2_are_the_squashed_baseline() {
        assert!(is_squashed_baseline_version(1));
        assert!(is_squashed_baseline_version(2));
        assert!(!is_squashed_baseline_version(3));
        assert!(!is_squashed_baseline_version(1053));
    }
}
