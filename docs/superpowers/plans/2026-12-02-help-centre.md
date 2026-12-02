# Help centre implementation plan

## First release

Build an in-app help centre where employees can answer routine questions and people who manage attendance or payroll can find guidance for the task on screen. Assume the audience is PayrollMY users. Give signed-out users a small account-access section so someone locked out can still use it.

Keep articles in the frontend repository, reviewed and released alongside the screens they describe. Use stable article slugs across English, Malay, Simplified Chinese and Traditional Chinese. The initial collection is small enough to search locally.

## Launch articles

| Audience        | Articles                                                                                             | What readers should be able to do                                                       |
| --------------- | ---------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| Signed out      | Reset my password · Get help when I lose my second factor                                            | Find the recovery screen or identify who can reset their second factor                  |
| Employee portal | Check in and out · Resolve a missed check-out · Find my payslip · Request leave and check its status | Complete each task or identify the person who can resolve a blocked step                |
| Managers and HR | Correct an attendance record · Review a leave request                                                | Find the record, understand the required reason for a correction, and verify the result |
| Payroll staff   | Preview a payroll run · Understand a blocked payroll run                                             | Distinguish a warning from a blocker and identify which prerequisite needs attention    |

These are proposed priorities based on the available workflows. Validate them with one employee, one attendance or HR operator and one payroll operator before expanding the collection.

## Delivery sequence

- [ ] **Verify the instructions.** Walk each task with a representative account in a test company. Record the exact button labels, required capability, destination, expected result and recovery step. Use the attendance service and payroll readiness documentation to verify edge cases. For example, explain whom to contact for an old open attendance record and when automatic PCB processing is unavailable. Keep all examples fictional.
- [ ] **Deliver one complete article through each entry point.** In frontend/src/lib/routes.ts and frontend/src/App.tsx, register /help and /help/:slug for public recovery, /portal/help and its article route in the portal, and /app/help and its article route in the operations shell. Reuse one article renderer and one catalogue. Add links on the login screen, in Sidebar.tsx, and in PortalLayout.tsx with a reachable mobile More entry. Confirm the user can return to the originating screen.
- [ ] **Finish the catalogue and translations.** For each slug, define its topic, audience, required capabilities and optional action destination using an existing route constant. Store titles, summaries, ordered steps, recovery guidance and search terms in a help domain under frontend/src/i18n/locales/ for all four locales. Match translated button names to the actual UI. Apply the same visibility check to browsing, search, action links and direct article URLs, using the active company's permissions. Publish only material suitable for distribution in the frontend bundle.
- [ ] **Make answers easy to find.** Group articles by task and search visible titles, summaries and keywords in the selected language. Include terms users bring to the screen, such as “clock out” and “gaji”. Support Chinese substring matching without requiring spaces. An empty query shows all available topics. A search with no matches offers a clear-search action. Add contextual links from attendance, payslips and payroll preview to the relevant article.
- [ ] **Verify and release.** Cover signed-out recovery, employee and manager visibility, payroll access gained through a permitted group, a company switch that removes access, unknown slugs, localized search and four-locale content parity in frontend tests. Manually check keyboard navigation, narrow-screen menus and article deep links after refresh. Run frontend lint, typecheck, tests and production build, plus the repository i18n scan. Refresh CodeGraph after implementation.

## Acceptance and upkeep

Release when a signed-out user can find password recovery, an employee on a phone can find a payslip from the corresponding guide, and a payroll operator can identify the next step for a blocked preview. Verify each action link opens a screen the current user can access. The person changing a documented workflow updates the affected article and translations in the same pull request. Use questions from the pilot to choose the next articles.
