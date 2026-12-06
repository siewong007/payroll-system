//! Pure property-based invariant tests across Domains 1–8 + exhaustive
//! 256-subset RBAC algebraic proof. No database required.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use axum::http::{HeaderMap, HeaderValue, header};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use proptest::prelude::*;
use rust_decimal::Decimal;
use time::{Date, Duration, Month, OffsetDateTime, PrimitiveDateTime, Time};
use uuid::Uuid;

use crate::core::client_ip::forwarded_ip;
use crate::core::cookie::{extract_refresh_token, validate_cookie_csrf_origin};
use crate::core::http_client::is_blocked_ip;
use crate::core::ip_prefix::{IpPrefix, canonical};
use crate::core::permission::{
    ALL_ROLES, Permission, filter_group_permissions_for_roles, role_permissions,
};
use crate::core::schedule::{next_daily_run_utc, next_hourly_run_utc};
use crate::core::timezone::{local_midnight_utc, sanitize as sanitize_tz};
use crate::core::upload_path::{sanitize_stored_name, validate_managed_upload_url};
use crate::models::audit::AuditLogWithUser;
use crate::models::company_network::NetworkCandidate;
use crate::models::statutory::{PcbBracketLookup, PcbInput};
use crate::services::attendance_device_service::{parse_p256_public_key, verify_p256_signature};
use crate::services::attendance_network_service::score_candidate;
use crate::services::audit_service::{redact_audit_logs, redact_foreign_company_ids};
use crate::services::csv_helpers::{cp39_field, neutralize_formula, sen_to_plain_rm};
use crate::services::eis_service::calculate_eis_with;
use crate::services::email_service::{sanitize_email_html, substitute_variables};
use crate::services::employee_import_service::parse_money_to_sen;
use crate::services::epf_service::{STATUTORY_MAX_AGE, derive_category_for};
use crate::services::leave_rules::{completed_service_years, compute_carry_forward_expiry};
use crate::services::merit_service::{band_for_score, month_bounds};
use crate::services::offboarding_service::{
    completed_months_in_final_year, prorate_annual_leave_s60e,
};
use crate::services::pcb_calculator::{
    calculate_additional_only_pcb_with, calculate_pcb_with, round_up_to_5_sen, round_up_to_ringgit,
};
use crate::services::shift_rules::{
    ArrivalStatus, DayPlan, ShiftTiming, arrival_status, shift_length_minutes,
};
use crate::services::socso_service::calculate_socso_with;
use crate::services::statutory_tables::{StatutoryTables, golden::golden_fixture};
use payroll_pdf::{mask_bank_account, mask_ic, sen_to_rm};

fn prop_cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(128)
}

fn arb_date(min_year: i32, max_year: i32) -> impl Strategy<Value = Date> {
    (min_year..=max_year, 1u8..=12, 1u8..=28).prop_map(|(y, m, d)| {
        let month = Month::try_from(m).expect("valid month");
        Date::from_calendar_date(y, month, d).expect("valid date")
    })
}

fn band_rank(band: &str) -> u8 {
    match band {
        "needs_improvement" => 0,
        "satisfactory" => 1,
        "good" => 2,
        "very_good" => 3,
        "excellent" => 4,
        _ => panic!("unknown merit band: {band}"),
    }
}

#[test]
fn rbac_exhaustive_256_role_subsets_preserve_walls_and_monotonicity() {
    assert_eq!(ALL_ROLES.len(), 8);

    let all_perm_keys: Vec<String> = Permission::ALL
        .iter()
        .map(|p| p.as_str().to_string())
        .collect();

    let mut by_mask: Vec<(Vec<String>, HashSet<Permission>, HashSet<Permission>)> =
        Vec::with_capacity(256);

    for mask in 0usize..256 {
        let roles: Vec<String> = ALL_ROLES
            .iter()
            .enumerate()
            .filter(|(bit, _)| (mask & (1 << bit)) != 0)
            .map(|(_, role)| (*role).to_string())
            .collect();

        let base_perms: HashSet<Permission> = roles
            .iter()
            .flat_map(|r| role_permissions(r).iter().copied())
            .collect();
        let group_perms = filter_group_permissions_for_roles(&roles, &all_perm_keys);

        let has_super_admin = roles.iter().any(|r| r == "super_admin");
        let has_payroll_role = roles
            .iter()
            .any(|r| r == "super_admin" || r == "payroll_admin" || r == "finance");
        let has_restricted_payroll = roles
            .iter()
            .any(|r| r == "exec" || r == "employee" || r == "manager" || r == "admin");
        let is_exec_only = roles.iter().any(|r| r == "exec")
            && !roles.iter().any(|r| r != "exec" && r != "employee");

        // 1. Groups NEVER grant platform-only or ManageCompanyGroups permissions.
        for p in &group_perms {
            assert!(
                !p.is_platform_only() && *p != Permission::ManageCompanyGroups,
                "mask={mask:#x} roles={roles:?} leaked platform/group-admin permission {p:?}"
            );
        }

        // 2. Non-payroll roles without an explicit payroll role NEVER get payroll group caps.
        if !has_payroll_role && has_restricted_payroll {
            for p in &group_perms {
                assert!(
                    !p.is_payroll_capability(),
                    "mask={mask:#x} roles={roles:?} escalated into payroll permission {p:?}"
                );
            }
        }

        // 3. Exec-only (or exec + employee) NEVER receives any write capability via roles or groups.
        if is_exec_only {
            for p in base_perms.iter().chain(group_perms.iter()) {
                assert!(
                    !p.is_write_capability(),
                    "exec-only roles={roles:?} gained write permission {p:?}"
                );
            }
        }

        // 4. Platform-only permissions belong exclusively to super_admin via base roles.
        if !has_super_admin {
            for p in base_perms.iter().chain(group_perms.iter()) {
                assert!(
                    !p.is_platform_only(),
                    "non-super_admin roles={roles:?} gained platform permission {p:?}"
                );
            }
        }

        by_mask.push((roles, base_perms, group_perms.into_iter().collect()));
    }

    // 5. Monotonicity: adding `payroll_admin` to `manager` must NOT strip payroll group permissions.
    let manager_bit = ALL_ROLES.iter().position(|r| *r == "manager").unwrap();
    let payroll_admin_bit = ALL_ROLES
        .iter()
        .position(|r| *r == "payroll_admin")
        .unwrap();
    let manager_only = &by_mask[1 << manager_bit].2;
    let manager_plus_payroll = &by_mask[(1 << manager_bit) | (1 << payroll_admin_bit)].2;
    assert!(manager_only.is_subset(manager_plus_payroll));
    assert!(manager_plus_payroll.contains(&Permission::ViewPayroll));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: prop_cases(), .. ProptestConfig::default() })]

    // ── Domain 1: Statutory & Payroll Arithmetic ────────────────────────────

    #[test]
    fn pcb_rounding_bounds_idempotency_and_monotonicity(
        x in -1_000_000i64..10_000_000,
        delta in 0i64..50_000,
    ) {
        let r5 = round_up_to_5_sen(x);
        let r100 = round_up_to_ringgit(x);
        if x <= 0 {
            prop_assert_eq!(r5, 0);
            prop_assert_eq!(r100, 0);
        } else {
            prop_assert!(r5 >= x && r5 - x < 5);
            prop_assert_eq!(r5 % 5, 0);
            prop_assert_eq!(round_up_to_5_sen(r5), r5);

            prop_assert!(r100 >= x && r100 - x < 100);
            prop_assert_eq!(r100 % 100, 0);
            prop_assert_eq!(round_up_to_ringgit(r100), r100);
        }
        let hi = x.saturating_add(delta);
        prop_assert!(round_up_to_5_sen(hi) >= r5);
        prop_assert!(round_up_to_ringgit(hi) >= r100);
    }

    #[test]
    fn epf_derive_category_total_and_age_boundary(
        age in 0i32..=110,
        residency_idx in 0usize..5,
        eff_date in arb_date(2024, 2027),
    ) {
        let residencies = ["citizen", "pr", "permanent_resident", "foreigner", " Citizen "];
        let cat = derive_category_for(age, residencies[residency_idx], eff_date);
        if age >= STATUTORY_MAX_AGE {
            prop_assert_eq!(cat, None);
        } else {
            prop_assert!(matches!(cat, Some("A" | "B" | "C" | "D" | "E" | "F")));
            if residencies[residency_idx] == "foreigner"
                && eff_date >= crate::services::epf_service::PART_F_EFFECTIVE_FROM
            {
                prop_assert_eq!(cat, Some("F"));
            }
        }
    }

    #[test]
    fn socso_eis_ceilings_flat_above_top_band_and_foreign_eis_zero(
        wage_a in 200_001i64..2_000_000,
        wage_b in 200_001i64..2_000_000,
        age in 18i32..=65,
        is_foreigner in any::<bool>(),
        prior_contributor in any::<bool>(),
    ) {
        let tables = golden_fixture();
        let sa = calculate_socso_with(&tables, wage_a, age, is_foreigner, prior_contributor).unwrap();
        let sb = calculate_socso_with(&tables, wage_b, age, is_foreigner, prior_contributor).unwrap();
        prop_assert!(sa.employee >= 0 && sa.employer >= 0);
        prop_assert_eq!((sa.employee, sa.employer), (sb.employee, sb.employer));

        let ea = calculate_eis_with(&tables, wage_a, age, is_foreigner, prior_contributor).unwrap();
        let eb = calculate_eis_with(&tables, wage_b, age, is_foreigner, prior_contributor).unwrap();
        prop_assert!(ea.employee >= 0 && ea.employer >= 0);
        prop_assert_eq!((ea.employee, ea.employer), (eb.employee, eb.employer));
        if is_foreigner {
            prop_assert_eq!((ea.employee, ea.employer), (0, 0));
        }
    }

    #[test]
    fn pcb_non_negative_bounded_and_bracket_gaps_rejected(
        normal_sen in 0i64..2_000_000,
        bonus_sen in 0i64..1_000_000,
        month in 1i32..=12,
        resident in any::<bool>(),
        gap in 1i64..50_000,
    ) {
        let tables = golden_fixture();
        let input = PcbInput {
            monthly_normal_remuneration: normal_sen,
            epf_employee_monthly: (normal_sen / 10).min(110_000),
            socso_employee_monthly: 220,
            eis_employee_monthly: 110,
            zakat_monthly: 0,
            marital_status: "single".into(),
            working_spouse: false,
            num_children: 0,
            months_worked: month,
            ytd_gross: 0,
            ytd_pcb: 0,
            ytd_epf: 0,
            ytd_socso: 0,
            ytd_eis: 0,
            ytd_zakat: 0,
            tp1_relief_ytd: 0,
            bonus_amount: bonus_sen,
            is_tax_resident: resident,
            is_disabled: false,
            spouse_disabled: false,
            num_disabled_children: 0,
            num_children_18_plus_edu: 0,
            bik_monthly: 0,
            vola_monthly: 0,
            epf_additional_monthly: 0,
        };
        let pcb = calculate_pcb_with(&tables, &input).unwrap();
        prop_assert!(pcb >= 0);
        prop_assert!(pcb <= normal_sen + bonus_sen + 100);

        let zero_bonus_input = PcbInput { bonus_amount: 0, ..input.clone() };
        let add_only =
            calculate_additional_only_pcb_with(&tables, &zero_bonus_input, 12 - month).unwrap();
        prop_assert_eq!(add_only, 0);

        let gapped = StatutoryTables::for_tests(
            crate::core::datetime::ymd(2025, 1, 1).unwrap(),
            vec![
                PcbBracketLookup {
                    chargeable_income_from: 0,
                    chargeable_income_to: 500_000,
                    tax_rate_percent: Decimal::ZERO,
                    cumulative_tax: 0,
                },
                PcbBracketLookup {
                    chargeable_income_from: 500_001 + gap,
                    chargeable_income_to: 10_000_000_000,
                    tax_rate_percent: Decimal::from(10),
                    cumulative_tax: 0,
                },
            ],
            HashMap::new(),
        );
        prop_assert!(gapped.validate_pcb_brackets().is_err());

        let finite_top = StatutoryTables::for_tests(
            crate::core::datetime::ymd(2025, 1, 1).unwrap(),
            vec![PcbBracketLookup {
                chargeable_income_from: 0,
                chargeable_income_to: 9_999_999_998,
                tax_rate_percent: Decimal::ZERO,
                cumulative_tax: 0,
            }],
            HashMap::new(),
        );
        prop_assert!(finite_top.validate_pcb_brackets().is_err());
    }

    // ── Domain 2: Shift, Schedule, Timezone, CIDR, Network & P-256 ──────────

    #[test]
    fn shift_length_complements_to_1440_and_open_plan_never_late(
        s_min in 0u32..1440,
        e_min in 0u32..1440,
        arr_min in 0u32..1440,
        grace in 0i32..=120,
    ) {
        let s = Time::from_hms((s_min / 60) as u8, (s_min % 60) as u8, 0).unwrap();
        let e = Time::from_hms((e_min / 60) as u8, (e_min % 60) as u8, 0).unwrap();
        if s_min != e_min {
            prop_assert_eq!(shift_length_minutes(s, e) + shift_length_minutes(e, s), 1440);
        } else {
            prop_assert_eq!(shift_length_minutes(s, e), 1440);
        }

        let arr_t = Time::from_hms((arr_min / 60) as u8, (arr_min % 60) as u8, 0).unwrap();
        let now = PrimitiveDateTime::new(
            crate::core::datetime::ymd(2026, 6, 15).unwrap(),
            arr_t,
        );
        prop_assert_eq!(
            arrival_status(now, DayPlan::Open, DayPlan::Open, DayPlan::Open),
            ArrivalStatus::Present
        );
        let plan_tight = DayPlan::Work(ShiftTiming::new(s, e, grace));
        let plan_loose = DayPlan::Work(ShiftTiming::new(s, e, grace + 15));
        if arrival_status(now, plan_tight, plan_tight, plan_tight) == ArrivalStatus::Present {
            prop_assert_eq!(
                arrival_status(now, plan_loose, plan_loose, plan_loose),
                ArrivalStatus::Present
            );
        }
    }

    #[test]
    fn schedulers_always_return_strictly_future_instants(
        unix_ts in 1_700_000_000i64..1_900_000_000,
        hour in 0u32..24,
        minute in 0u32..60,
    ) {
        let now = OffsetDateTime::from_unix_timestamp(unix_ts).unwrap();
        prop_assert!(next_daily_run_utc(now, hour, minute) > now);
        prop_assert!(next_hourly_run_utc(now, minute) > now);
    }

    #[test]
    fn timezone_midnight_deltas_within_dst_bounds_and_sanitize_no_panic(
        tz_idx in 0usize..4,
        d in arb_date(2020, 2030),
        raw_utf8 in any::<String>(),
    ) {
        let zones = ["Asia/Kuala_Lumpur", "America/New_York", "Europe/London", "UTC"];
        let tz = crate::core::timezone::parse(zones[tz_idx]).unwrap();
        let next = d.next_day().unwrap();
        let delta_secs = (local_midnight_utc(next, &tz) - local_midnight_utc(d, &tz)).whole_seconds();
        prop_assert!((23 * 3600..=25 * 3600).contains(&delta_secs));
        let sanitized = sanitize_tz(Some(raw_utf8));
        prop_assert!(!sanitized.is_empty());
    }

    #[test]
    fn ip_prefix_and_network_scoring_invariants(
        a in any::<u8>(),
        b in any::<u8>(),
        c in any::<u8>(),
        d in any::<u8>(),
        prefix_len in 0u8..=32,
        denied in 0i64..1_000_000,
        employees in 0i64..50,
    ) {
        let ip = IpAddr::V4(Ipv4Addr::new(a, b, c, d));
        let mapped = IpAddr::V6(Ipv4Addr::new(a, b, c, d).to_ipv6_mapped());
        prop_assert_eq!(canonical(mapped), ip);

        let cidr = IpPrefix::new(ip, prefix_len).unwrap();
        let parsed = IpPrefix::parse(&cidr.to_string()).unwrap();
        prop_assert_eq!(parsed, cidr);
        prop_assert!(cidr.contains(cidr.network()));
        prop_assert!(cidr.contains(ip));

        // Private / link-local / CGNAT IPv4 must be rejected by parse_approvable
        prop_assert!(IpPrefix::parse_approvable("10.0.0.1").is_err());
        prop_assert!(IpPrefix::parse_approvable("192.168.1.0/24").is_err());
        prop_assert!(IpPrefix::parse_approvable("100.64.0.1").is_err());

        let cand = NetworkCandidate {
            network: "203.0.113.7".into(),
            prefix_len: 32,
            distinct_employees: employees,
            anchored_employees: 0,
            observation_count: employees,
            anchored_count: 0,
            denied_count: denied,
            distinct_denied_employees: denied.min(100),
            first_seen_at: OffsetDateTime::UNIX_EPOCH,
            last_seen_at: OffsetDateTime::UNIX_EPOCH,
        };
        let scored = score_candidate(cand);
        prop_assert!(!scored.is_anchored);
        if employees < 3 {
            prop_assert!(!scored.is_proposable);
        }
    }

    #[test]
    fn p256_device_verify_roundtrip_bitflip_and_fuzz_no_panic(
        purpose in "[a-z_]{3,16}",
        nonce in "[A-Za-z0-9_-]{8,40}",
        flip_byte in 0usize..64,
        flip_bit in 0u8..8,
        fuzz_key in ".*",
        fuzz_sig in ".*",
    ) {
        let _ = parse_p256_public_key(&fuzz_key);
        let _ = verify_p256_signature(&fuzz_key, &purpose, &nonce, &fuzz_sig);

        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref()).unwrap();
        let pub_b64 = URL_SAFE_NO_PAD.encode(pair.public_key().as_ref());

        let msg = format!("payroll-att-device:v1:{purpose}:{nonce}");
        let sig = pair.sign(&rng, msg.as_bytes()).unwrap();
        let sig_b64 = URL_SAFE_NO_PAD.encode(sig.as_ref());
        prop_assert!(verify_p256_signature(&pub_b64, &purpose, &nonce, &sig_b64));

        let mut mutated = sig.as_ref().to_vec();
        mutated[flip_byte] ^= 1 << flip_bit;
        let bad_b64 = URL_SAFE_NO_PAD.encode(&mutated);
        prop_assert!(!verify_p256_signature(&pub_b64, &purpose, &nonce, &bad_b64));
    }

    // ── Domains 3 & 4: Leave Rules & Offboarding Proration ──────────────────

    #[test]
    fn leave_service_years_and_offboarding_monotonic(
        joined in arb_date(2015, 2024),
        res_early in arb_date(2025, 2026),
        extra_days in 0i64..200,
        expiry_months in -3i32..=12,
        entitled in 0u32..=30,
    ) {
        let res_late = res_early + Duration::days(extra_days);
        let sy_early = completed_service_years(joined, res_early);
        let sy_late = completed_service_years(joined, res_late);
        prop_assert!(sy_early >= 0 && sy_late >= sy_early);

        let cf = compute_carry_forward_expiry(2026, expiry_months);
        if expiry_months <= 0 {
            prop_assert_eq!(cf, None);
        } else {
            let exp = cf.unwrap();
            // Always last day of its month (tomorrow has month != exp.month)
            prop_assert_ne!(exp.next_day().unwrap().month(), exp.month());
        }

        let ent = Decimal::from(entitled);
        let p_early = prorate_annual_leave_s60e(ent, joined, res_early, 2025);
        let p_late = prorate_annual_leave_s60e(ent, joined, res_late, 2025);
        prop_assert!(p_early >= Decimal::ZERO && p_early <= ent);
        prop_assert!(p_late >= p_early && p_late <= ent);
        prop_assert!(completed_months_in_final_year(joined, res_early, 2025) <= 12);
    }

    // ── Domains 5–8: Cookies, XFF, Audit Redaction, Merit, CSV, Uploads, SSRF, HTML, PDF ──

    #[test]
    fn cookies_origin_and_xff_anti_spoofing(
        left_ip in any::<Ipv4Addr>(),
        right_ip in any::<Ipv4Addr>(),
        tok_a in "[A-Za-z0-9_-]{8,24}",
        tok_b in "[A-Za-z0-9_-]{8,24}",
    ) {
        let mut h = HeaderMap::new();
        h.insert(
            "x-forwarded-for",
            HeaderValue::from_str(&format!("{left_ip}, {right_ip}")).unwrap(),
        );
        prop_assert_eq!(forwarded_ip(&h), Some(IpAddr::V4(right_ip)));

        // Duplicate refresh cookies must be rejected
        let mut cookie_hdrs = HeaderMap::new();
        cookie_hdrs.append(
            header::COOKIE,
            HeaderValue::from_str(&format!("payroll_refresh={tok_a}; payroll_refresh={tok_b}")).unwrap(),
        );
        prop_assert_eq!(extract_refresh_token(&cookie_hdrs, "https://app.example.com"), None);

        // Exact origin prefix spoof rejected
        let mut origin_hdrs = HeaderMap::new();
        origin_hdrs.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://app.example.com.evil.com"),
        );
        prop_assert!(validate_cookie_csrf_origin(&origin_hdrs, "https://app.example.com").is_err());
    }

    #[test]
    fn audit_redaction_strips_foreign_tenants_and_payroll_payload(
        foreign_id in any::<u128>(),
        home_id in any::<u128>(),
        salary in 100_000i64..1_000_000,
    ) {
        let foreign_uuid = Uuid::from_u128(foreign_id);
        let home_uuid = Uuid::from_u128(home_id);
        prop_assume!(foreign_uuid != home_uuid);

        let mut logs = vec![AuditLogWithUser {
            id: Uuid::now_v7(),
            company_id: Some(home_uuid),
            user_id: None,
            action: "update".into(),
            entity_type: "payroll_item".into(),
            entity_id: None,
            old_values: Some(serde_json::json!({
                "company_id": foreign_uuid.to_string(),
                "bank_account_number": "1234567890",
                "net_salary": salary
            })),
            new_values: None,
            ip_address: None,
            user_agent: None,
            description: Some(format!("Paid RM {salary}")),
            created_at: OffsetDateTime::UNIX_EPOCH,
            user_email: None,
            user_full_name: None,
        }];

        let allowed = HashSet::from([home_uuid]);
        redact_foreign_company_ids(&mut logs, &allowed);
        let dumped = serde_json::to_string(&logs).unwrap();
        prop_assert!(!dumped.contains(&foreign_uuid.to_string()));

        redact_audit_logs(&mut logs, true, true, true, None);
        prop_assert_eq!(logs[0].description.as_deref(), Some("[REDACTED]"));
        let dumped2 = serde_json::to_string(&logs).unwrap();
        prop_assert!(!dumped2.contains("1234567890"));
    }

    #[test]
    fn merit_csv_money_and_formula_neutralization_invariants(
        score_a in i64::MIN..=i64::MAX,
        delta in 0u64..1_000_000,
        sen in 0i64..=100_000_000,
        raw in "[=+-@\t\r A-Za-z0-9]{0,32}",
    ) {
        let score_b = score_a.saturating_add_unsigned(delta);
        prop_assert!(band_rank(band_for_score(score_b)) >= band_rank(band_for_score(score_a)));
        prop_assert!(month_bounds("2026-13").is_err());

        let formatted = sen_to_plain_rm(sen);
        prop_assert_eq!(parse_money_to_sen(&formatted), Ok(sen));

        let n1 = neutralize_formula(&raw);
        let n2 = neutralize_formula(&n1);
        prop_assert_eq!(&n1, &n2);
        prop_assert_eq!(cp39_field(&cp39_field(&raw)), cp39_field(&raw));
    }

    #[test]
    fn upload_path_confinement_and_ssrf_blocks(
        fuzz in ".*",
        a in any::<u8>(),
        b in any::<u8>(),
    ) {
        prop_assert!(sanitize_stored_name("../etc/passwd").is_err());
        prop_assert!(sanitize_stored_name("a/b").is_err());
        prop_assert!(sanitize_stored_name("a\\b").is_err());
        let evil_url = format!("https://evil.com/{fuzz}");
        prop_assert!(validate_managed_upload_url(&evil_url).is_err());

        if let Ok(name) = sanitize_stored_name(&fuzz) {
            prop_assert!(!name.contains('/'));
            prop_assert!(!name.contains('\\'));
            prop_assert!(!name.contains('\0'));
        }

        prop_assert!(is_blocked_ip(IpAddr::V4(Ipv4Addr::new(127, a, b, 1))));
        prop_assert!(is_blocked_ip(IpAddr::V4(Ipv4Addr::new(10, a, b, 1))));
        prop_assert!(is_blocked_ip(IpAddr::V4(Ipv4Addr::new(169, 254, a, b))));
        prop_assert!(is_blocked_ip(IpAddr::V6(Ipv4Addr::new(127, 0, 0, 1).to_ipv6_mapped())));
        prop_assert!(is_blocked_ip(IpAddr::V6(Ipv6Addr::LOCALHOST)));
        prop_assert!(!is_blocked_ip(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))));
    }

    #[test]
    fn email_html_single_pass_substitution_and_pdf_masks(
        emp_no in "[A-Za-z0-9]{1,12}",
        ic in ".{0,20}",
        acct in ".{0,24}",
        sen in -10_000_000i64..=10_000_000,
    ) {
        // Recursive placeholder expansion must never occur in substitute_variables
        let rendered = substitute_variables(
            "Hi {{employee_name}} / {{company_name}}",
            "{{company_name}}",
            &emp_no,
            "a@b.test",
            "Eng",
            "IT",
            "2026-01-01",
            "SecretCo",
        );
        prop_assert_eq!(rendered, "Hi {{company_name}} / SecretCo");

        let html = format!("<p onclick=\"alert(1)\">{ic}</p><script>alert(2)</script>");
        let clean1 = sanitize_email_html(&html);
        let clean2 = sanitize_email_html(&clean1);
        prop_assert_eq!(&clean1, &clean2);
        prop_assert!(!clean1.contains("<script"));
        prop_assert!(!clean1.contains("onclick="));

        let _ = mask_ic(&ic);
        let _ = mask_bank_account(&acct);
        let rm = sen_to_rm(sen);
        prop_assert!(rm.contains('.'));
    }
}
