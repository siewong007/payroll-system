export const help = {
  "title": "Help centre",
  "search": "Search help articles",
  "noResults": "No matching articles.",
  "clear": "Clear search",
  "unavailable": "Article unavailable",
  "browse": "Browse help",
  "topics": {
    "account": "Account access",
    "attendance": "Attendance",
    "selfService": "Employee self-service",
    "approvals": "Approvals",
    "payroll": "Payroll"
  },
  "articles": {
    "reset-password": {
      "title": "Reset my password",
      "summary": "Request a password reset email.",
      "keywords": "password reset, forgot password, sign in",
      "step1": "On the sign-in screen, select Forgot password?",
      "step2": "Enter the email address for your PayrollMY account and submit the form.",
      "step3": "Open the reset link in the email and set a new password.",
      "recovery": "Check your spam folder. If the email still does not arrive, ask your company administrator to confirm your account email."
    },
    "lost-second-factor": {
      "title": "Get help when I lose my second factor",
      "summary": "Recover access when you cannot generate a two-factor authentication code.",
      "keywords": "2FA, MFA, authenticator, lost phone",
      "step1": "If you have a saved recovery code, select “$t(auth.moreOptions)” and then “$t(auth.recoveryCode)” on the sign-in screen. Enter your account email and the recovery code.",
      "step2": "If you cannot sign in with a code, contact your company administrator to arrange a reset by a system super admin.",
      "step3": "After a reset, sign in again and set up two-factor authentication in your account security settings.",
      "recovery": "Share your account email with support. Keep your password and authentication codes private."
    },
    "check-in-and-out": {
      "title": "Check in and out",
      "summary": "Record the start and end of your shift.",
      "keywords": "clock in, clock out, QR, Face ID",
      "step1": "Open your attendance screen or scan the QR code provided by your workplace, depending on the method your company has enabled.",
      "step2": "Follow the prompts to check in when you start work and check out when you finish.",
      "step3": "Open My Attendance and verify the recorded times.",
      "recovery": "If check-in is rejected, follow the message on screen or ask your attendance administrator for help."
    },
    "missed-check-out": {
      "title": "Resolve a missed check-out",
      "summary": "Find an open attendance record and get it corrected.",
      "keywords": "clock out, forgotten, overnight shift",
      "step1": "Open My Attendance and check which record has no check-out time.",
      "step2": "If the check-in was within the last 24 hours, use your usual attendance method to check out now.",
      "step3": "For an older record or a time that needs correcting, contact your attendance administrator with the date and actual end time.",
      "recovery": "An overnight shift can end on the next calendar day. Give the administrator both dates if they differ."
    },
    "find-payslip": {
      "title": "Find my payslip",
      "summary": "View or download a published payslip.",
      "keywords": "salary, wages, payslip, PDF, gaji",
      "step1": "Open My Payslips in the employee portal.",
      "step2": "Select the payslip for the pay period you need.",
      "step3": "Select Download PDF to keep a copy.",
      "recovery": "If the period is missing, ask your payroll team whether its payslip has been published."
    },
    "request-leave": {
      "title": "Request leave and check its status",
      "summary": "Submit a leave request and track the decision.",
      "keywords": "leave balance, annual leave, pending",
      "step1": "Open Leave and check the available balance for the leave type.",
      "step2": "Select $t(portal.leave.apply), choose the type and dates, and submit the form.",
      "step3": "Open the “$t(portal.leave.tabs.requests)” tab to see whether the application is pending, approved or rejected.",
      "recovery": "If a request is blocked or the balance looks incorrect, contact HR before submitting another request."
    },
    "correct-attendance": {
      "title": "Correct an attendance record",
      "summary": "Update a recorded time and document the reason.",
      "keywords": "missed punch, amend, check-out",
      "step1": "Open Attendance, then Records, and filter to the employee and date. To correct your own record, you can also open $t(portal.myAttendance.title) and use $t(portal.myAttendance.historyTitle).",
      "step2": "Select $t(attendance.records.editRecord) for the record, make the correction and enter the $t(attendance.edit.reason).",
      "step3": "Save the change and check the updated times.",
      "recovery": "If Edit is unavailable, ask someone with permission to manage attendance."
    },
    "import-roster": {
      "title": "Import an Excel roster",
      "summary": "Set staff shifts for one week, or start a weekly pattern, from a workbook.",
      "keywords": "excel, roster, shift, import, flexi, template",
      "step1": "Open $t(attendance.page.title), then $t(attendance.page.tabs.shifts). Select $t(attendance.shifts.rosterImport.title). Choose $t(attendance.shifts.rosterImport.week_only) or $t(attendance.shifts.rosterImport.repeat_weekly). Set $t(attendance.shifts.rosterImport.weekOf) or $t(attendance.shifts.editor.effectiveFrom) to today or later, then select $t(attendance.shifts.rosterImport.template).",
      "step2": "On the Employee roster sheet, keep one row for each employee number. In a day cell, enter Flexi, Off, Company, a shift name from the Shift settings sheet, or hours such as 22:00-07:00 grace 10. Leave a cell blank to keep that day's current shift. If grace is omitted, it is 15 minutes, and the start time must differ from the end time.",
      "step3": "On the Shift settings sheet, copy Example Night and rename it, or edit a row that already has a template ID. Choose the start and end hour from 1 to 24; 24 is midnight. Example Night itself is not imported. For mode work, grace minutes are from 0 to 120, and a blank grace means 15. For mode open, leave the times and grace blank. Leave the built-in Flexi, Off, and Company rows unchanged. A new name that uses one of those words must start with “Shift: ”.",
      "step4": "Upload the .xlsx file and select $t(attendance.shifts.bulk.review). Check each person's proposed days and any $t(attendance.shifts.rosterImport.settings).",
      "step5": "When the review shows $t(attendance.shifts.bulk.conflict), choose $t(attendance.shifts.bulk.replace) or $t(attendance.shifts.bulk.exclude) for that person. Then select $t(attendance.shifts.rosterImport.confirm) and $t(attendance.shifts.rosterImport.publishChanges).",
      "step6": "Open the imported week and confirm the shifts. Choosing $t(attendance.shifts.rosterImport.week_only) applies the dates in that workbook from today onward. Choosing $t(attendance.shifts.rosterImport.repeat_weekly) starts on the date you chose and leaves earlier weeks unchanged.",
      "recovery": "The file must be the downloaded .xlsx template, and the week cannot be entirely in the past. An unknown employee number or shift name stops the review. If the roster changes while you are reviewing, select $t(attendance.shifts.bulk.refresh) and preview the workbook again before publishing."
    },
    "review-leave": {
      "title": "Review a leave request",
      "summary": "Check request details and record a decision.",
      "keywords": "approve, reject, pending leave",
      "step1": "Open $t(approvals.title) and select $t(approvals.tabs.leave).",
      "step2": "Open the pending request by selecting its row. In the summary, review the employee, leave type and dates and add review notes if needed.",
      "step3": "Select $t(common.approve) or $t(common.reject) in the summary. Use the corresponding status filter to verify the decision.",
      "recovery": "Check the status filter if the request disappears from the pending list."
    },
    "preview-payroll": {
      "title": "Preview a payroll run",
      "summary": "Review payroll calculations and diagnostics before processing.",
      "keywords": "calculate, review, payroll group",
      "step1": "Open $t(payroll.process.title) and select the payroll group, year and month. The app fills in the pay date.",
      "step2": "Select $t(payroll.process.reviewButton) to review the calculation and any warnings or blocking issues.",
      "step3": "Check the totals and address blocking issues before processing the run.",
      "recovery": "If the preview is blocked, use the diagnostic message to identify which prerequisite needs attention."
    },
    "blocked-payroll": {
      "title": "Understand a blocked payroll run",
      "summary": "Identify what must be resolved before processing payroll.",
      "keywords": "blocked, statutory rules, opening balances, PCB, MTD",
      "step1": "Select the payroll group, year and month, then choose $t(payroll.process.reviewButton) and read the blocking messages.",
      "step2": "Identify the prerequisite named in each message. Missing verified statutory rules or unreconciled opening balances need review by your payroll team.",
      "step3": "Run the preview again after the prerequisite is resolved. Review warnings separately before processing.",
      "recovery": "If automatic PCB calculation is unavailable, ask the payroll lead about the externally verified payroll import workflow."
    },
    "opening-balances": {
      "title": "Import and reconcile YTD opening balances",
      "summary": "Migrate January–November year-to-date payroll totals with 12-field control verification.",
      "keywords": "YTD, opening balances, migration, TP3, CP38, reconciliation",
      "step1": "Open $t(payroll.openingBalances.title), select the tax year, and choose $t(payroll.openingBalances.importButton).",
      "step2": "Upload your CSV or JSON file and check all 12 control totals before importing the draft batch.",
      "step3": "Have a second payroll approver verify the figures and select $t(payroll.openingBalances.reconcileAction) so the engine activates the balances.",
      "recovery": "Reconciliation enforces four-eyes control: the user who imported the draft batch cannot reconcile it."
    },
    "statutory-governance": {
      "title": "Stage and verify statutory rule sets",
      "summary": "Manage EPF, SOCSO, EIS, LINDUNG 24 JAM, and PCB effective-dated schedules for 2027 readiness.",
      "keywords": "statutory rules, EPF, SOCSO, EIS, PCB, SHA-256, 2027",
      "step1": "Open $t(platformAdmin.statutory.title) and review the current-year and next-year coverage readiness cards.",
      "step2": "Clone an existing schedule into a new prototype rule set for the upcoming effective dates and inspect its brackets.",
      "step3": "Verify the prototype with an HTTPS source URL, version label, 64-character SHA-256 checksum, and step-up password before running payroll in that period.",
      "recovery": "Retired rule sets remain archived for historical audit and cannot cover new payroll periods."
    },
    "attendance-payroll-staging": {
      "title": "Stage unpaid absences from attendance",
      "summary": "Turn unexcused absent attendance days into draft payroll deduction adjustments.",
      "keywords": "absent, attendance, unpaid leave, payroll deduction, staging",
      "step1": "Open $t(payroll.process.title), select the payroll year and month, and select $t(payroll.process.stageFromAttendance) in adjustments.",
      "step2": "Review the listed employees, absent dates (approved leave is excluded automatically), and daily rate deductions.",
      "step3": "Select the employees to stage and confirm so each receives a draft deduction entry before running the payroll preview.",
      "recovery": "Employees already staged for that period are skipped automatically to prevent duplicate deductions."
    },
    "offboarding-settlement": {
      "title": "Calculate final settlement and stage leave encashment",
      "summary": "Preview prorated final salary, Employment Act 1955 annual leave encashment, and CP22A readiness.",
      "keywords": "resignation, offboarding, final pay, leave encashment, ORP, CP22A",
      "step1": "Set a resignation date on the employee record or enter a what-if date in the $t(employees.offboarding.title) panel.",
      "step2": "Review prorated salary, unused annual leave calculated at basic salary divided by 26 days, and the offboarding checklist.",
      "step3": "When the saved resignation date is final, select $t(employees.offboarding.stageEncashment) to queue the taxable leave encashment into the final pay period.",
      "recovery": "Save the employee resignation date before staging entries or generating Form CP22A."
    },
    "merit-late-assist": {
      "title": "Review late arrivals and export merit scores",
      "summary": "Download monthly merit CSV summaries and record per-minute demerits from late check-ins.",
      "keywords": "merit, demerit, late arrival, CSV export, per minute",
      "step1": "Open $t(merit.title) for the target month and select $t(merit.lateAssistButton).",
      "step2": "Inspect employees with late check-ins, computed minutes late against their shift, and suggested per-minute demerit points.",
      "step3": "Select $t(merit.recordLate) on unrecorded rows to post the demerit entry, or select $t(merit.exportCsv) to download the summary table.",
      "recovery": "If no per-minute item matches a department, load the default hotel catalog or add a per-minute late item first."
    },
    "off-cycle-payroll": {
      "title": "Run an off-cycle, bonus, or final-settlement payroll",
      "summary": "Process multiple payroll runs in the same month without overwriting an existing regular cycle.",
      "keywords": "off-cycle, bonus, commission, final settlement, multiple payroll runs",
      "step1": "Open $t(payroll.process.title), choose the payroll group, year, and month, and pick an off-cycle run type under $t(payroll.process.runTypeLabel).",
      "step2": "Optionally select specific active employees under $t(payroll.process.employeeFilterLabel) and click $t(payroll.process.reviewButton).",
      "step3": "Review the calculated totals and statutory deductions, then submit the draft run so it receives its own sequential run number.",
      "recovery": "Regular monthly runs allow only one active run per group and period; switch to Bonus, Commission, Off-Cycle, or Final Settlement for additional runs."
    },
    "multi-level-approvals": {
      "title": "Configure multi-level approval rules, delegations, and profile changes",
      "summary": "Manage hierarchical two-step approvals, out-of-office delegations, salary change reviews, and employee profile updates.",
      "keywords": "approvals, hierarchy, delegation, two-step, salary change, profile update",
      "step1": "Open $t(approvals.title) and use the Team or All Company filter to focus on direct reports or company-wide requests.",
      "step2": "Review pending Leave, Claims, Overtime, $t(approvals.tabs.salary_changes), and $t(approvals.tabs.profile_changes), ensuring Level 2 sign-offs come from a different approver than Level 1.",
      "step3": "Open the $t(approvals.tabs.governance) tab to add threshold-based two-level approval rules or schedule an out-of-office approval delegation.",
      "recovery": "If an approval requires a higher role at Level 2 or a different reviewer from Level 1, escalate to an authorized manager or HR approver."
    },
    "shift-swaps-and-breaks": {
      "title": "Log attendance breaks and request shift swaps",
      "summary": "Start or end lunch, rest, or prayer breaks during an active shift and propose shift swaps with colleagues.",
      "keywords": "breaks, shift swap, portal attendance, colleague",
      "step1": "Check in for your shift on $t(portal.myAttendance.title) to unlock the Break Tracker card.",
      "step2": "Use the break type buttons to start a break and select End Break when resuming work.",
      "step3": "In the Shift Swaps card, pick a colleague and target date to submit a swap request; after your colleague accepts, a manager approves it.",
      "recovery": "Shift swap dates cannot be in the past, and only one active break may be open at a time."
    },
    "company-user-groups": {
      "title": "Manage company permission groups safely",
      "summary": "Create department permission groups bounded by your own assigned permissions.",
      "keywords": "user groups, permissions, delegation, role access",
      "step1": "Open $t(nav.userGroups) from the administration menu.",
      "step2": "Create a group or edit an existing group whose permissions are within your own access scope.",
      "step3": "Assign members to the group so they gain additive company-level permissions without exposing platform-wide controls.",
      "recovery": "Groups containing permissions above your own role remain read-only; ask a super admin to modify them."
    }
  },
  "newTab": "Opens in a new tab."
};
