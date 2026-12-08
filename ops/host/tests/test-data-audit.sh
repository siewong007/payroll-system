#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=../bin/data-audit.sh
source "$here/bin/data-audit.sh"

grep -Fq "lower(btrim(c.name)) = 'salim inn'" <<<"$(audit_co_cte)"
grep -Fq "LIKE 'ekoway%'" <<<"$(audit_co_cte)"

sql=$(audit_cnt_sql "SELECT company_id, d FROM a")
audit_sql_is_read_only "$sql"
grep -Fq 'LEFT JOIN f ON f.company_id = co.id' <<<"$sql"

audit_sql_is_read_only "SELECT 1"
audit_sql_is_read_only "SHOW timezone"
! audit_sql_is_read_only "UPDATE employees SET is_active = false"
! audit_sql_is_read_only "SELECT 1; DELETE FROM attendance_records"
! audit_sql_is_read_only "WITH x AS (DELETE FROM attendance_records RETURNING 1) SELECT * FROM x"
! audit_sql_is_read_only "WITH x AS (INSERT INTO attendance_records DEFAULT VALUES RETURNING 1) SELECT * FROM x"
! audit_sql_is_read_only "SET default_transaction_read_only = off"

src=$(cat "$here/bin/data-audit.sh")
grep -Fq 'default_transaction_read_only=on' <<<"$src"
# The script must never select secrets or personal identifiers into its output.
! grep -Eiq 'password_hash|token_hash|reset_token|secret_encrypted|public_key_raw|bank_account_number[^=]*\|\||full_name|last_used_ip|ip_address' <<<"$(grep -E '^(cnt|grp|raw) ' "$here/bin/data-audit.sh" | grep -Ev "bank_account_number IS NULL|bank_account_number)=''")"
# No mutation statements anywhere in the check definitions.
! grep -E '^(cnt|grp|raw) ' "$here/bin/data-audit.sh" | grep -Eiq '(insert into|update [a-z_]+ set|delete from|truncate|drop table|alter table)'

echo 'data-audit tests passed'
