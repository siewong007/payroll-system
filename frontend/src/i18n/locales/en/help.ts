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
      "step1": "Open Attendance, then Records. Use the filters to find the employee and date.",
      "step2": "Select $t(attendance.records.editRecord) for the record, make the correction and enter the $t(attendance.edit.reason).",
      "step3": "Save the change and check the updated times in Records.",
      "recovery": "If Edit is unavailable, ask someone with permission to manage attendance."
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
    }
  },
  "newTab": "Opens in a new tab."
};
