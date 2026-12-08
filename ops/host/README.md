# Host ops for vps-av1w (AIC VPS)

Monitoring, alerting, backup and hardening for the shared AIC VPS that runs
PayrollMY, Salim Inn (+ staging), Ekoway (HitPay sandbox retired 29 Nov 2026) and Grace Ride.
Everything here is **free**: no service in this folder needs a card or can
bill. Installed by [`.github/workflows/host-ops.yml`](../../.github/workflows/host-ops.yml)
over the same pinned SSH path as the app deploys; there is no interactive step.

## What it installs

| Piece                                                                                                                                                                                                                      | Schedule (MYT)     | Needs an account?                                                   |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------ | ------------------------------------------------------------------- |
| HTML (plus plain-text) mail alert + recovery mail on every monitored job (6 h reminder while failing)                                                                                                                      | on each run        | No - uses the host's existing postfix/Gmail relay and `ALERT_EMAIL` |
| Heartbeats to healthchecks.io for every job (catches jobs that stop running)                                                                                                                                               | on each run        | healthchecks.io free (`HC_PING_KEY`)                                |
| `host-ops-check`: inode use, container restarts / OOM kills, Docker reclaimable space (strict systemd sandboxing)                                                                                                          | hourly             | No                                                                  |
| `host-ops-graceride-backup`: nightly verified `pg_dump` of grace-ride-db, 14 kept (strict systemd sandboxing)                                                                                                              | 01:50              | No                                                                  |
| `host-ops-offsite`: encrypted (rclone crypt) copy of all four stacks' backups, 14 days kept (strict systemd sandboxing)                                                                                                    | 03:15              | Free Google Drive account (`OFFSITE_*`)                             |
| `host-ops-restore-drill`: restore newest dumps into a throwaway, network-less container (strict systemd sandboxing)                                                                                                        | 1st of month 04:00 | No                                                                  |
| `host-ops-prune`: `docker image prune` (dangling only) + build cache older than 7 days (strict systemd sandboxing)                                                                                                         | Sun 04:30          | No                                                                  |
| `host-ops-security`: Lynis report, fail2ban counts, pending updates, SSH settings (strict systemd sandboxing)                                                                                                              | 2nd of month 05:00 | No                                                                  |
| fail2ban sshd jail (6 failures / 10 min -> 1 h ban, escalating; private ranges ignored)                                                                                                                                    | always             | No                                                                  |
| unattended-upgrades: security only, no auto-reboot, Docker/containerd/Caddy excluded                                                                                                                                       | daily              | No                                                                  |
| Cloudflare Origin CA certs into Caddy (validated, reverted on any failure)                                                                                                                                                 | on install         | Cloudflare dashboard (`CF_ORIGIN_*_PEM`)                            |
| Grafana Alloy -> Grafana Cloud free: host + container metrics, journal + container logs (`loki.process "redact"` scrubs JWTs/Bearer/secrets under strict systemd sandboxing)                                               | always             | Grafana Cloud free (`GC_*`)                                         |
| SSH keys-only (`sshd-host-ops.conf`: `AuthenticationMethods publickey`, `PermitEmptyPasswords no`, `MaxAuthTries 3`, `LoginGraceTime 30`, no TCP/agent/X11 forwarding; retained unless `SSH_ALLOW_PASSWORD_ROLLBACK=true`) | on install         | Opt-in variable `SSH_DISABLE_PASSWORD=true`                         |

`.github/workflows/uptime.yml` probes all public endpoints, the SSH port and
edge-certificate expiry every 10 minutes from GitHub's runners; a failed run
emails the repository owner.

## Secrets (GitHub -> Settings -> Environments -> production)

Each feature stays off until its secret exists. Deleting a secret turns the
feature off on the next run. [`.github/workflows/host-ops.yml`](../../.github/workflows/host-ops.yml) validates workflow inputs before SSH and scopes incoming secrets per mode so read-only modes never receive write-only secrets.

| Secret                                                                    | Value                                                                                                      |
| ------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| `ALERT_EMAIL`                                                             | Address that receives alerts                                                                               |
| `HC_PING_KEY`                                                             | healthchecks.io -> Project -> Settings -> "Ping key"                                                       |
| `OFFSITE_RCLONE_CONF`                                                     | The `[offsite]` section printed by `rclone config` (Google Drive, scope `drive.file`)                      |
| `OFFSITE_CRYPT_PASSWORD`                                                  | A long random passphrase. **Store a copy outside this server**, or the off-host copies cannot be decrypted |
| `GC_PROM_URL`, `GC_PROM_USER`                                             | Grafana Cloud -> Prometheus -> "Remote write endpoint" URL and username (numeric)                          |
| `GC_LOKI_URL`, `GC_LOKI_USER`                                             | Grafana Cloud -> Loki -> push URL (`.../loki/api/v1/push`) and username                                    |
| `GC_API_TOKEN`                                                            | Grafana Cloud access policy token with `metrics:write` and `logs:write`                                    |
| `CF_ORIGIN_PAYROLL_PEM`, `CF_ORIGIN_SALIMINN_PEM`, `CF_ORIGIN_EKOWAY_PEM` | Cloudflare Origin CA certificate **and** private key pasted together (PEM), hostnames `zone` + `*.zone`    |

Variable (not secret): `SSH_DISABLE_PASSWORD` = `true` once you have confirmed
you can log in with your own SSH key.

After adding secrets: Actions -> "Host ops (vps-av1w)" -> Run workflow ->
mode `install`. Mode `report` prints a read-only status. Mode `audit` takes a
read-only snapshot (resources, updates, Docker, firewall, SSH, Caddy, PostgreSQL,
backups, secret-file permissions, timers, response times) and mails it, redacted,
to the alert address; the public log shows section names only.

## Pausing Salim Inn staging

Actions -> **Host ops (vps-av1w)** -> Run workflow (branch `master`):

| mode             | effect                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `staging-stop`   | Final staging DB backup (aborts if it fails), disables `saliminn-staging-backup(-health).timer`, mutes the on-host workflow-monitor staging checks (original saved), skips healthchecks.io pings for staging jobs, serves a 503 "Staging is paused" page on staging.saliminn.my, stops `saliminn-staging-*` containers with restart policy `no`. Volumes, uploads, images and secrets stay. Writes `/opt/saliminn-staging/PAUSED`, which the hotel repo's _Deploy staging_ workflow honours. |
| `staging-start`  | Starts the containers in order (db -> backend -> frontend) and waits for health, restores the saved Caddy site config and the timers, removes the marker.                                                                                                                                                                                                                                                                                                                                    |
| `staging-status` | Read-only state, memory and timers.                                                                                                                                                                                                                                                                                                                                                                                                                                                          |

## Other modes & one-off runbooks

| mode             | effect                                                                                                                                                                                                                                                                                                                                                                                     |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `mail-test`      | Send one HTML + plain-text test email to `ALERT_EMAIL`.                                                                                                                                                                                                                                                                                                                                    |
| `sandbox-plan`   | Read-only: what retiring the Ekoway HitPay sandbox would back up and remove.                                                                                                                                                                                                                                                                                                               |
| `sandbox-retire` | The sandbox is retired (29 Nov 2026). Final backup (verified pg_dump, raw volume tarball, app dir, container config, Caddy block) to `/root/retired/hitpay-sandbox-<UTC>/` (0700, files 0600), then removes its containers, volumes, networks, images, app dir and Caddy site, and drops it from workflow-monitor and the pause registry. Aborts with nothing removed if the backup fails. |
| `sandbox-status` | Read-only: anything of the sandbox still on the host.                                                                                                                                                                                                                                                                                                                                      |

| `kiosk-access` | Read-only: aggregate totals for privileged accounts and kiosk credentials. Public Actions output does not include account membership or kiosk inventory rows. |
| `attendance-roweslee` | Read-only: reconstruct why the employee matching "roweslee" was marked late (work schedule, grace, recent check-ins in MYT). Public Actions output is numeric totals only; the detailed report is mailed to the alert address. Nothing is changed. |
| `kiosk-salim-inn` | One-off: create (or reuse) an active Salim Inn kiosk labelled "Salim Inn Front Desk". Uses the same hash-and-insert path as the app. Does not un-revoke older sample kiosks or change geofence / attendance. The display URL is written only to a root-only file on the server; the public log prints an RSA-OAEP ciphertext of that URL, never the secret. |
| `ekoway-users` | Read-only: inventory login accounts with Ekoway Hardware membership, classified as reset candidates, skipped (admin / super admin / also another company), or needs confirmation. Public Actions output is numeric totals only; the detailed report is mailed to the alert address. Nothing is changed. |
| `ekoway-test-passwords` | One-off: apply pre-hashed bcrypt passwords from the `EKOWAY_TEST_PASSWORD_HASHES` GitHub environment secret to eligible Ekoway Hardware-only non-admin test accounts. The secret is read from the incoming bundle only and is not installed on the host. Admin, super admin, multi-company, and unconfirmed accounts are never updated, even if present in the secret. Matching sessions are revoked. Public Actions output is totals only; the mailed report lists login names, never hashes or plaintext. |
| `smtp-status` | Read-only: whether the PayrollMY app SMTP mailer (forgot-password, welcome, letters) is configured. Reports set/unset for each `SMTP_*` variable and the non-secret host, port, and From values. `SMTP_PASSWORD` is never printed. Also counts recent reset requests and mailer log lines. Public Actions output is the same non-secret summary; a detailed copy is mailed to the alert address. Nothing is changed. |
| `smtp-install` | One-off: write Gmail SMTP settings from incoming GitHub production secrets into `/opt/payroll/secrets.env` (other entries kept, mode 0600) and recreate `payroll-backend`. Runs an AUTH-only precheck first. The app password is never printed, never installed under `/opt/host-ops`, and is not required as a GitHub secret after this write (`deploy.sh` sources `secrets.env`). |
| `smtp-test-send` | One-off: send a single test message to the configured From address and try the loopback forgot-password path, then count `System email sent` log lines. The app password is never printed. Does not use staff mailboxes. |
| `smtp-reset-rurin` | One-off: look up the login matching "rurin". If there is exactly one active match with a recent unfulfilled forgot-password request, mint a fresh 1-hour token the same way the app does (expire older unused requests, store only the hash) and send the standard reset email over the app SMTP settings. Public Actions output is the masked email, company, role, and times; the raw token and reset link are never printed or mailed. |

| `salim-inn-working-days-status` | Read-only: Salim Inn company working-day flags and weekend attendance totals for the last 90 days. Public output is totals and the pattern name only; employee numbers (no names, bank, IC, salary, or email) are mailed. Nothing is changed. Ekoway is not queried. |
| `salim-inn-working-days-apply` | One-off: set the unique active company named Salim Inn to all 7 days working. Does not change attendance records, the unpaid-leave divisor, or any other company (including Ekoway). Public output is the before/after pattern and the same totals as status. |

| `salim-inn-auto-absent-preview` | Read-only: how many Salim Inn staff the auto-absent job would mark this Saturday and Sunday. Uses the same 7-day skip as the app (no personal shift = not marked). Public output is totals only. Nothing is changed. Ekoway is not queried. |
| `data-audit` | Read-only production data audit for every active company (labelled Ekoway / Salim Inn / Other), attendance first: open and stale records, duplicate or overlapping punches, absurd durations, overnight and timezone attribution, late/absent flags against the effective shift, absences on leave or holidays, staff with no shift, inactive staff, kiosk/QR/geo/device flags, manual edits without audit rows, overtime inputs, leave balances, payroll-after-attendance changes, orphans and indexes. Every statement runs with `default_transaction_read_only=on` and is a single `WITH/SELECT/SHOW`. Public output is counts and distributions only: no names, IC, bank, salary, email, tokens, kiosk links or IP addresses. Statistics-based checks (index scans, seq/idx ratios) are since the last Postgres stats reset. |
| `attendance-fixes-preview` | Read-only, every active company (Ekoway / Salim Inn / Other): auto-generated placeholder absences (deletable vs kept because a processed payroll run covers them or an unpaid-absence deduction is staged), staff enrolled in attendance (personal shift or a real punch), auto-absent and stale check-in closer run log for the last 3 days, auto-closed and open check-ins, early-leave counts and April 2026 Salim Inn consistency. Counts only. |
| `attendance-fixes-apply` | One-off: full `pg_dump` to `/opt/payroll/backups/attendance-pre-cleanup-<utc>.dump` and a copy of every placeholder in `ops_backup.attendance_placeholders_<utc>`, then, in one transaction, deletes only placeholders (status absent, no creator, the job's note, no punch) that are outside processed payroll periods and not staged. HR-entered absences and punches are never touched. Public output is per-company counts: backed up, deleted, kept. |

Pause registry: `/var/lib/host-ops/paused/<staging|sandbox>`. While a target is listed, `job-result.sh` sends no mail and no heartbeat for its jobs, Host ops mails show it as PAUSED, the uptime check shows PAUSED, and `workflow-monitor.sh` is re-rendered from its saved original (`/var/lib/host-ops/paused/.workflow-monitor.sh.orig`) without that target's checks. Restore drill, off-host copy and the security report never covered staging or the sandbox, and `docker-prune` removes only dangling images and old build cache, never stopped containers or volumes.
Saved state lives in `/var/lib/host-ops/staging-pause/` and `/var/lib/host-ops/paused/`. Production saliminn, the HitPay sandbox and other stacks are never touched.

## Recovering off-host backups

```bash
# On any machine with rclone and the same [offsite] remote configured:
export RCLONE_CONFIG_OFFSITECRYPT_TYPE=crypt
export RCLONE_CONFIG_OFFSITECRYPT_REMOTE=offsite:vps-av1w-backups
export RCLONE_CONFIG_OFFSITECRYPT_FILENAME_ENCRYPTION=standard
export RCLONE_CONFIG_OFFSITECRYPT_DIRECTORY_NAME_ENCRYPTION=true
export RCLONE_CONFIG_OFFSITECRYPT_PASSWORD=$(rclone obscure 'the OFFSITE_CRYPT_PASSWORD value')
rclone ls offsitecrypt:
rclone copy offsitecrypt:payroll ./restore/payroll
```

Online-shopping archives are additionally `age`-encrypted by their own backup
job; decrypt them with that stack's offline key.

## One-off attendance operational workflows

The two manual `workflow_dispatch` workflows (`attendance-warn-rollout.yml` and `verify-attendance-rotation.yml`) used to apply and verify the one-off `1051` attendance `none` → `warn` device-mode rollout and ES256 key-algorithm migration have been completed and retired to minimize production SSH workflow surface.
