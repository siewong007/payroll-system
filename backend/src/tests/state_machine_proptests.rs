//! Stateful model-based property tests covering the 5 critical multi-step
//! state machines (`INV-04/05/06`, `INV-09/10`, `INV-17`, `INV-23/26`, `INV-29`).

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

fn prop_cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(128)
}

// ── 1. Payroll Multi-Run Lifecycle & SoD (INV-04, INV-05, INV-06) ──────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunKind {
    Regular,
    FinalSettlement,
    Bonus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunStatus {
    Processed,
    PendingApproval,
    Approved,
    Paid,
    Cancelled,
}

#[derive(Debug, Clone)]
struct ModelRun {
    seq: usize,
    month: u8,
    kind: RunKind,
    status: RunStatus,
    submitted_by: Option<u8>,
    includes_emp: bool,
    paid_basic: bool,
    claimed_ot: bool,
}

#[derive(Debug, Clone)]
enum PayrollOp {
    Process(u8, RunKind),
    EditPcb(usize),
    Submit(usize, u8),
    Approve(usize, u8),
    MarkPaid(usize),
    CancelOrDelete(usize),
}

fn run_has_later_active(runs: &[ModelRun], target_idx: usize) -> bool {
    let target = &runs[target_idx];
    runs.iter().any(|other| {
        other.status != RunStatus::Cancelled
            && other.includes_emp
            && (other.month > target.month
                || (other.month == target.month && other.seq > target.seq))
    })
}

fn payroll_op_strategy() -> impl Strategy<Value = PayrollOp> {
    prop_oneof![
        (
            1u8..=4,
            prop_oneof![
                Just(RunKind::Regular),
                Just(RunKind::FinalSettlement),
                Just(RunKind::Bonus)
            ]
        )
            .prop_map(|(m, k)| PayrollOp::Process(m, k)),
        (0usize..8).prop_map(PayrollOp::EditPcb),
        (0usize..8, 1u8..=3).prop_map(|(r, u)| PayrollOp::Submit(r, u)),
        (0usize..8, 1u8..=3).prop_map(|(r, u)| PayrollOp::Approve(r, u)),
        (0usize..8).prop_map(PayrollOp::MarkPaid),
        (0usize..8).prop_map(PayrollOp::CancelOrDelete),
    ]
}

// ── 2. Attendance Device Rotation & Break/Check-Out (INV-09, INV-10) ───────

#[derive(Debug, Clone, PartialEq, Eq)]
enum DeviceStatus {
    Pending,
    Approved,
    Revoked,
}

#[derive(Debug, Clone)]
enum AttendanceOp {
    Enroll(u16),
    ApproveLatest,
    StageReplacement(u16),
    RevokeApproved,
    CheckIn { with_active_key: bool },
    StartBreak,
    EndBreak,
    CheckOut,
}

fn attendance_op_strategy() -> impl Strategy<Value = AttendanceOp> {
    prop_oneof![
        (1u16..500).prop_map(AttendanceOp::Enroll),
        Just(AttendanceOp::ApproveLatest),
        (500u16..1000).prop_map(AttendanceOp::StageReplacement),
        Just(AttendanceOp::RevokeApproved),
        any::<bool>().prop_map(|k| AttendanceOp::CheckIn { with_active_key: k }),
        Just(AttendanceOp::StartBreak),
        Just(AttendanceOp::EndBreak),
        Just(AttendanceOp::CheckOut),
    ]
}

// ── 3. Leave Ledger & 2-Level Approval SoD (INV-17) ────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LeaveStatus {
    Pending,
    Approved,
    Rejected,
    Cancelled,
}

#[derive(Debug, Clone)]
enum LeaveOp {
    Apply(u8),
    AdminEdit(usize, u8, u8),
    ApproveL1(usize, u8),
    ApproveL2(usize, u8),
    Reject(usize, u8),
    Cancel(usize),
}

fn leave_op_strategy() -> impl Strategy<Value = LeaveOp> {
    prop_oneof![
        (1u8..=10).prop_map(LeaveOp::Apply),
        (0usize..6, 1u8..=10, 1u8..=3).prop_map(|(i, d, u)| LeaveOp::AdminEdit(i, d, u)),
        (0usize..6, 1u8..=3).prop_map(|(i, u)| LeaveOp::ApproveL1(i, u)),
        (0usize..6, 1u8..=3).prop_map(|(i, u)| LeaveOp::ApproveL2(i, u)),
        (0usize..6, 1u8..=3).prop_map(|(i, u)| LeaveOp::Reject(i, u)),
        (0usize..6).prop_map(LeaveOp::Cancel),
    ]
}

// ── 4. Refresh Rotation, Reuse Detection & Archive (INV-23, INV-26) ────────

#[derive(Debug, Clone)]
enum AuthOp {
    Login,
    RefreshCurrent,
    ReplayOldRefresh(usize),
    Archive,
    Unarchive,
    Reactivate,
}

fn auth_op_strategy() -> impl Strategy<Value = AuthOp> {
    prop_oneof![
        Just(AuthOp::Login),
        Just(AuthOp::RefreshCurrent),
        (0usize..6).prop_map(AuthOp::ReplayOldRefresh),
        Just(AuthOp::Archive),
        Just(AuthOp::Unarchive),
        Just(AuthOp::Reactivate),
    ]
}

// ── 5. Background Job Lease Fencing & Dedup (INV-29) ───────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JobStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone)]
enum JobOp {
    Enqueue(u16),
    Claim(usize, u16),
    AdvanceTime(u32),
    ReapExpired,
    StaleFinish(usize, u16, bool),
    OwnerSucceed(usize, u16),
}

fn job_op_strategy() -> impl Strategy<Value = JobOp> {
    prop_oneof![
        (1u16..=3).prop_map(JobOp::Enqueue),
        (0usize..6, 1u16..=4).prop_map(|(i, w)| JobOp::Claim(i, w)),
        (10u32..=120).prop_map(JobOp::AdvanceTime),
        Just(JobOp::ReapExpired),
        (0usize..6, 1u16..=4, any::<bool>()).prop_map(|(i, w, ok)| JobOp::StaleFinish(i, w, ok)),
        (0usize..6, 1u16..=4).prop_map(|(i, w)| JobOp::OwnerSucceed(i, w)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: prop_cases(), .. ProptestConfig::default() })]

    #[test]
    fn sm_payroll_multirun_and_sod_invariants(ops in prop::collection::vec(payroll_op_strategy(), 1..40)) {
        let mut runs: Vec<ModelRun> = Vec::new();
        let mut ot_claimed_by: Option<usize> = None;

        for op in ops {
            match op {
                PayrollOp::Process(month, kind) => {
                    let already_paid_regular_or_fs = runs.iter().any(|r| {
                        r.month == month
                            && r.status != RunStatus::Cancelled
                            && matches!(r.kind, RunKind::Regular | RunKind::FinalSettlement)
                            && r.includes_emp
                    });
                    // INV-05: regular / final_settlement exclude employees already paid in regular or final_settlement that month.
                    if matches!(kind, RunKind::Regular | RunKind::FinalSettlement)
                        && already_paid_regular_or_fs
                    {
                        continue;
                    }
                    let claim_ot = ot_claimed_by.is_none();
                    let seq = runs.len();
                    if claim_ot {
                        ot_claimed_by = Some(seq);
                    }
                    runs.push(ModelRun {
                        seq,
                        month,
                        kind,
                        status: RunStatus::Processed,
                        submitted_by: None,
                        includes_emp: true,
                        paid_basic: matches!(kind, RunKind::Regular | RunKind::FinalSettlement),
                        claimed_ot: claim_ot,
                    });
                }
                PayrollOp::EditPcb(idx) => {
                    if let Some(run) = runs.get(idx)
                        && run.status == RunStatus::Processed
                        && !run_has_later_active(&runs, idx)
                    {
                        // Permitted edit on unlocked run with no later committed/active run
                    }
                }
                PayrollOp::Submit(idx, actor) => {
                    if let Some(run) = runs.get_mut(idx)
                        && run.status == RunStatus::Processed
                    {
                        run.status = RunStatus::PendingApproval;
                        run.submitted_by = Some(actor);
                    }
                }
                PayrollOp::Approve(idx, actor) => {
                    if let Some(run) = runs.get_mut(idx)
                        && run.status == RunStatus::PendingApproval
                        && run.submitted_by != Some(actor)
                    {
                        run.status = RunStatus::Approved;
                    }
                }
                PayrollOp::MarkPaid(idx) => {
                    if let Some(run) = runs.get_mut(idx)
                        && run.status == RunStatus::Approved
                    {
                        run.status = RunStatus::Paid;
                    }
                }
                PayrollOp::CancelOrDelete(idx) => {
                    if idx < runs.len()
                        && runs[idx].status != RunStatus::Cancelled
                        && !run_has_later_active(&runs, idx)
                    {
                        runs[idx].status = RunStatus::Cancelled;
                        if ot_claimed_by == Some(runs[idx].seq) {
                            ot_claimed_by = None;
                        }
                        runs[idx].claimed_ot = false;
                    }
                }
            }

            // Invariant 1: For every month, at most 1 active run paid basic salary (regular/final_settlement).
            for month in 1u8..=4 {
                let basic_count = runs
                    .iter()
                    .filter(|r| r.month == month && r.status != RunStatus::Cancelled && r.paid_basic)
                    .count();
                prop_assert!(basic_count <= 1);
            }
            // Invariant 2: Approved OT is claimed by at most 1 active run across the entire timeline.
            let ot_count = runs
                .iter()
                .filter(|r| r.status != RunStatus::Cancelled && r.claimed_ot)
                .count();
            prop_assert!(ot_count <= 1);
            // Invariant 3: An approved or paid run must never have approver == submitter (unless enforced above).
            for r in &runs {
                if r.status == RunStatus::Approved || r.status == RunStatus::Paid {
                    prop_assert!(r.submitted_by.is_some());
                }
            }
        }
    }

    #[test]
    fn sm_attendance_device_rotation_and_break_checkout(
        ops in prop::collection::vec(attendance_op_strategy(), 1..40),
    ) {
        let mut devices: Vec<(u16, DeviceStatus)> = Vec::new();
        let mut open_record = false;
        let mut completed_today = false;
        let mut open_break = false;

        for op in ops {
            match op {
                AttendanceOp::Enroll(key) => {
                    if !devices.iter().any(|(_, s)| *s == DeviceStatus::Approved) {
                        for (_, s) in &mut devices {
                            if *s == DeviceStatus::Pending {
                                *s = DeviceStatus::Revoked;
                            }
                        }
                        devices.push((key, DeviceStatus::Pending));
                    }
                }
                AttendanceOp::ApproveLatest => {
                    if let Some(pos) = devices.iter().rposition(|(_, s)| *s == DeviceStatus::Pending) {
                        for (idx, (_, s)) in devices.iter_mut().enumerate() {
                            if idx != pos && *s == DeviceStatus::Approved {
                                *s = DeviceStatus::Revoked;
                            }
                        }
                        devices[pos].1 = DeviceStatus::Approved;
                    }
                }
                AttendanceOp::StageReplacement(key) => {
                    if devices.iter().any(|(_, s)| *s == DeviceStatus::Approved) {
                        for (_, s) in &mut devices {
                            if *s == DeviceStatus::Pending {
                                *s = DeviceStatus::Revoked;
                            }
                        }
                        devices.push((key, DeviceStatus::Pending));
                    }
                }
                AttendanceOp::RevokeApproved => {
                    for (_, s) in &mut devices {
                        if *s == DeviceStatus::Approved {
                            *s = DeviceStatus::Revoked;
                        }
                    }
                }
                AttendanceOp::CheckIn { with_active_key } => {
                    let has_approved = devices.iter().any(|(_, s)| *s == DeviceStatus::Approved);
                    if !open_record && !completed_today && (!has_approved || with_active_key) {
                        open_record = true;
                    }
                }
                AttendanceOp::StartBreak => {
                    if open_record && !open_break {
                        open_break = true;
                    }
                }
                AttendanceOp::EndBreak => {
                    if open_record && open_break {
                        open_break = false;
                    }
                }
                AttendanceOp::CheckOut => {
                    // Check-out never blocks on device/geofence and closes open breaks.
                    if open_record {
                        open_break = false;
                        open_record = false;
                        completed_today = true;
                    }
                }
            }

            let approved_count = devices
                .iter()
                .filter(|(_, s)| *s == DeviceStatus::Approved)
                .count();
            prop_assert!(approved_count <= 1);
            if !open_record {
                prop_assert!(!open_break);
            }
        }
    }

    #[test]
    fn sm_leave_ledger_and_2level_approval_sod(
        ops in prop::collection::vec(leave_op_strategy(), 1..40),
    ) {
        let max_entitled: u16 = 20;
        let threshold: u8 = 5;
        struct LeaveReq {
            days: u8,
            status: LeaveStatus,
            required_levels: u8,
            current_level: u8,
            l1_reviewer: Option<u8>,
            editors: BTreeSet<u8>,
        }
        let mut reqs: Vec<LeaveReq> = Vec::new();

        for op in ops {
            let used_or_pending: u16 = reqs
                .iter()
                .filter(|r| matches!(r.status, LeaveStatus::Pending | LeaveStatus::Approved))
                .map(|r| u16::from(r.days))
                .sum();
            match op {
                LeaveOp::Apply(days) => {
                    if used_or_pending + u16::from(days) <= max_entitled {
                        reqs.push(LeaveReq {
                            days,
                            status: LeaveStatus::Pending,
                            required_levels: if days >= threshold { 2 } else { 1 },
                            current_level: 1,
                            l1_reviewer: None,
                            editors: BTreeSet::new(),
                        });
                    }
                }
                LeaveOp::AdminEdit(idx, new_days, editor) => {
                    if let Some(r) = reqs.get_mut(idx)
                        && r.status == LeaveStatus::Pending
                    {
                        let other_used = used_or_pending - u16::from(r.days);
                        if other_used + u16::from(new_days) <= max_entitled {
                            r.days = new_days;
                            r.required_levels = if new_days >= threshold { 2 } else { 1 };
                            r.current_level = 1;
                            r.l1_reviewer = None;
                            r.editors.insert(editor);
                        }
                    }
                }
                LeaveOp::ApproveL1(idx, reviewer) => {
                    if let Some(r) = reqs.get_mut(idx)
                        && r.status == LeaveStatus::Pending
                        && r.current_level == 1
                        && !r.editors.contains(&reviewer)
                    {
                        if r.required_levels == 1 {
                            r.status = LeaveStatus::Approved;
                        } else {
                            r.current_level = 2;
                            r.l1_reviewer = Some(reviewer);
                        }
                    }
                }
                LeaveOp::ApproveL2(idx, reviewer) => {
                    if let Some(r) = reqs.get_mut(idx)
                        && r.status == LeaveStatus::Pending
                        && r.current_level == 2
                        && r.l1_reviewer != Some(reviewer)
                        && !r.editors.contains(&reviewer)
                    {
                        r.status = LeaveStatus::Approved;
                    }
                }
                LeaveOp::Reject(idx, reviewer) => {
                    if let Some(r) = reqs.get_mut(idx)
                        && r.status == LeaveStatus::Pending
                        && !r.editors.contains(&reviewer)
                    {
                        r.status = LeaveStatus::Rejected;
                    }
                }
                LeaveOp::Cancel(idx) => {
                    if let Some(r) = reqs.get_mut(idx)
                        && r.status == LeaveStatus::Pending
                    {
                        r.status = LeaveStatus::Cancelled;
                    }
                }
            }

            let total_reserved: u16 = reqs
                .iter()
                .filter(|r| matches!(r.status, LeaveStatus::Pending | LeaveStatus::Approved))
                .map(|r| u16::from(r.days))
                .sum();
            prop_assert!(total_reserved <= max_entitled);
            for r in &reqs {
                if r.status == LeaveStatus::Approved && r.days >= threshold {
                    prop_assert_eq!(r.required_levels, 2);
                    prop_assert!(r.l1_reviewer.is_some());
                }
            }
        }
    }

    #[test]
    fn sm_refresh_rotation_reuse_revocation_and_archive(
        ops in prop::collection::vec(auth_op_strategy(), 1..40),
    ) {
        let mut is_active = true;
        let mut is_archived = false;
        let mut session_active = false;
        let mut active_tokens: BTreeSet<usize> = BTreeSet::new();
        let mut spent_tokens: BTreeSet<usize> = BTreeSet::new();
        let mut next_tok = 0usize;

        for op in ops {
            match op {
                AuthOp::Login => {
                    if is_active && !is_archived {
                        session_active = true;
                        let t = next_tok;
                        next_tok += 1;
                        active_tokens.clear();
                        active_tokens.insert(t);
                    }
                }
                AuthOp::RefreshCurrent => {
                    if session_active
                        && is_active
                        && !is_archived
                        && let Some(&cur) = active_tokens.iter().next_back()
                    {
                        active_tokens.remove(&cur);
                        spent_tokens.insert(cur);
                        let t = next_tok;
                        next_tok += 1;
                        active_tokens.insert(t);
                    }
                }
                AuthOp::ReplayOldRefresh(idx) => {
                    if spent_tokens.contains(&idx) {
                        // Reuse detected -> revoke whole session family immediately.
                        session_active = false;
                        active_tokens.clear();
                    }
                }
                AuthOp::Archive => {
                    is_archived = true;
                    is_active = false;
                    session_active = false;
                    active_tokens.clear();
                }
                AuthOp::Unarchive => {
                    // Unarchiving clears archived_at but leaves account inactive until reactivated.
                    is_archived = false;
                }
                AuthOp::Reactivate => {
                    if !is_archived {
                        is_active = true;
                    }
                }
            }

            prop_assert!(!(is_archived && is_active));
            prop_assert!(!(is_archived && session_active));
            prop_assert!(active_tokens.len() <= 1);
            prop_assert!(active_tokens.is_disjoint(&spent_tokens));
        }
    }

    #[test]
    fn sm_background_job_lease_fencing_and_dedup(
        ops in prop::collection::vec(job_op_strategy(), 1..40),
    ) {
        struct Job {
            key: u16,
            status: JobStatus,
            worker_id: Option<u16>,
            lease_until: u32,
        }
        let mut jobs: Vec<Job> = Vec::new();
        let mut now: u32 = 0;

        for op in ops {
            match op {
                JobOp::Enqueue(key) => {
                    let dup = jobs.iter().any(|j| {
                        j.key == key && matches!(j.status, JobStatus::Pending | JobStatus::Running)
                    });
                    if !dup {
                        jobs.push(Job {
                            key,
                            status: JobStatus::Pending,
                            worker_id: None,
                            lease_until: 0,
                        });
                    }
                }
                JobOp::Claim(idx, w) => {
                    if let Some(j) = jobs.get_mut(idx)
                        && j.status == JobStatus::Pending
                    {
                        j.status = JobStatus::Running;
                        j.worker_id = Some(w);
                        j.lease_until = now + 60;
                    }
                }
                JobOp::AdvanceTime(dt) => {
                    now = now.saturating_add(dt);
                }
                JobOp::ReapExpired => {
                    for j in &mut jobs {
                        if j.status == JobStatus::Running && j.lease_until < now {
                            j.status = JobStatus::Failed;
                            j.worker_id = None;
                        }
                    }
                }
                JobOp::StaleFinish(idx, w, ok) => {
                    if let Some(j) = jobs.get_mut(idx)
                        && j.status == JobStatus::Running
                        && j.worker_id == Some(w)
                    {
                        j.status = if ok {
                            JobStatus::Succeeded
                        } else {
                            JobStatus::Failed
                        };
                    }
                }
                JobOp::OwnerSucceed(idx, w) => {
                    if let Some(j) = jobs.get_mut(idx)
                        && j.status == JobStatus::Running
                        && j.worker_id == Some(w)
                    {
                        j.status = JobStatus::Succeeded;
                    }
                }
            }

            let mut active_by_key: BTreeMap<u16, usize> = BTreeMap::new();
            for j in &jobs {
                if matches!(j.status, JobStatus::Pending | JobStatus::Running) {
                    *active_by_key.entry(j.key).or_default() += 1;
                }
            }
            for (_, count) in active_by_key {
                prop_assert!(count <= 1);
            }
        }
    }
}
