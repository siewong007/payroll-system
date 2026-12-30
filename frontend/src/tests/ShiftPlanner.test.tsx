import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ShiftsTab } from '@/components/attendance/ShiftsTab';
import * as shifts from '@/api/shifts';

vi.mock('@/api/shifts', async (importOriginal) => {
  const actual = await importOriginal<typeof shifts>();
  return {
    ...actual,
    getShiftOverview: vi.fn(),
    getWeekRoster: vi.fn(),
    listShiftTemplates: vi.fn(),
    getEmployeeShifts: vi.fn(),
    saveEmployeeShifts: vi.fn(),
    setDatedShifts: vi.fn(),
    setShiftOffDays: vi.fn(),
    copyPreviousWeek: vi.fn(),
    previewRosterImport: vi.fn(),
    publishRosterImport: vi.fn(),
    downloadRosterTemplate: vi.fn(),
  };
});

const today = '2026-12-02';
const chosenDate = '2026-12-08';
const employee = {
  employee_id: 'aina',
  full_name: 'Aina',
  employee_number: 'E01',
  department: 'Reception',
  mode: 'default' as const,
  start_time: '09:00',
  end_time: '18:00',
  grace_minutes: 15,
  template_name: null,
  has_own_schedule: true,
  current_effective_from: null,
  next_effective_from: null,
  off_once: false,
};
const version = (effective_from: string, fridayOff: boolean): shifts.ScheduleVersion => ({
  effective_from,
  saved_at: effective_from,
  days: Array.from({ length: 7 }, (_, day_of_week) => ({
    day_of_week,
    mode: fridayOff && day_of_week === 5 ? 'off' : 'default',
    start_time: null,
    end_time: null,
    grace_minutes: null,
    shift_template_id: null,
    template_name: null,
  })),
});
const detail: shifts.EmployeeShiftDetail = {
  ...employee,
  today,
  company_default: { start_time: '09:00', end_time: '18:00', grace_minutes: 15 },
  versions: [version('2026-12-14', false), version('2026-12-07', true)],
};

function renderPlanner() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <ShiftsTab />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(shifts.getShiftOverview).mockImplementation(async (date = today) => ({
    date,
    company_default: detail.company_default,
    employees: [
      date >= '2026-12-07'
        ? {
            ...employee,
            mode: 'work',
            start_time: '22:00',
            end_time: '07:00',
            template_name: 'Night',
          }
        : employee,
    ],
  }));
  vi.mocked(shifts.getEmployeeShifts).mockResolvedValue(detail);
  vi.mocked(shifts.saveEmployeeShifts).mockResolvedValue(detail);
  vi.mocked(shifts.setDatedShifts).mockResolvedValue({ date: chosenDate, updated: 1 });
  vi.mocked(shifts.setShiftOffDays).mockResolvedValue({ date: chosenDate, updated: 1 });
  vi.mocked(shifts.copyPreviousWeek).mockResolvedValue({
    source_start_date: '2026-11-23',
    target_start_date: '2026-11-30',
    updated_employees: 1,
    updated_days: 7,
  });
  vi.mocked(shifts.getWeekRoster).mockImplementation(async (startDate = '2026-11-30') => {
    const startMs = Date.parse(`${startDate}T00:00:00Z`);
    const weekDays = Array.from({ length: 7 }, (_, i) =>
      new Date(startMs + i * 86_400_000).toISOString().slice(0, 10),
    );
    const overviews = await Promise.all(weekDays.map((d) => shifts.getShiftOverview(d)));
    const empMap = new Map<string, shifts.WeekRosterEmployee>();
    for (let i = 0; i < weekDays.length; i += 1) {
      const ov = overviews[i];
      for (const row of ov.employees) {
        let entry = empMap.get(row.employee_id);
        if (!entry) {
          entry = {
            employee_id: row.employee_id,
            full_name: row.full_name,
            employee_number: row.employee_number,
            department: row.department,
            has_own_schedule: row.has_own_schedule,
            current_effective_from: row.current_effective_from,
            next_effective_from: row.next_effective_from,
            weekly_scheduled_minutes: 0,
            rest_days_count: 0,
            monthly_ot_minutes: 0,
            warnings: [],
            days: [],
          };
          empMap.set(row.employee_id, entry);
        }
        entry.days.push({
          date: weekDays[i],
          day_of_week: new Date(`${weekDays[i]}T00:00:00Z`).getUTCDay(),
          mode: row.mode,
          start_time: row.start_time,
          end_time: row.end_time,
          grace_minutes: row.grace_minutes,
          unpaid_break_minutes: null,
          shift_template_id: null,
          template_name: row.template_name,
          scheduled_minutes: row.mode === 'off' ? 0 : 480,
          off_once: row.off_once,
          has_date_override: false,
          is_holiday: false,
          holiday_name: null,
          on_leave: false,
          leave_type_name: null,
          leave_status: null,
        });
      }
    }
    return {
      start_date: weekDays[0],
      end_date: weekDays[6],
      today,
      company_default: detail.company_default,
      employees: [...empMap.values()],
      daily_coverage: weekDays.map((d, i) => ({
        date: d,
        scheduled_count: overviews[i].employees.filter((e) => e.mode !== 'off').length,
        off_count: overviews[i].employees.filter((e) => e.mode === 'off').length,
        leave_count: 0,
        is_holiday: false,
        holiday_name: null,
        by_template: [],
      })),
    };
  });
  vi.mocked(shifts.listShiftTemplates).mockResolvedValue([
    {
      is_open: false,
      id: 'late',
      company_id: 'company',
      name: 'Late',
      start_time: '15:00',
      end_time: '23:00',
      grace_minutes: 10,
      created_at: '',
      updated_at: '',
    },
  ]);
});

afterEach(() => vi.unstubAllGlobals());

describe('shift planner', () => {
  it('opens the weekly Excel roster import', async () => {
    const user = userEvent.setup();
    renderPlanner();
    expect(screen.getByRole('link', { name: /Import an Excel roster/ })).toHaveAttribute(
      'href',
      '/app/help/import-roster',
    );
    await user.click(await screen.findByRole('button', { name: 'Import Excel roster' }));
    const dialog = within(await screen.findByRole('dialog'));
    expect(dialog.getByLabelText('Excel workbook')).toHaveAttribute('accept', '.xlsx');
    expect(dialog.getByRole('button', { name: 'Review changes' })).toBeDisabled();
  });

  it.each([
    ['week_only', 'This week only'],
    ['repeat_weekly', 'Repeat weekly'],
  ] as const)('publishes a settings-only import with scope %s', async (scope, label) => {
    const user = userEvent.setup();
    const batch = { effective_from: chosenDate, scope, rows: [], settings: [] };
    vi.mocked(shifts.previewRosterImport).mockResolvedValue({
      batch,
      staff: [],
      preview: { token: 'reviewed', employees: [], company_default: null },
      setting_changes: [
        {
          name: 'Relief',
          mode: 'open',
          created: true,
          start_time: null,
          end_time: null,
          grace_minutes: null,
        },
      ],
    });
    vi.mocked(shifts.publishRosterImport).mockResolvedValue({ published: 0 });
    renderPlanner();
    await user.click(await screen.findByRole('button', { name: 'Import Excel roster' }));
    const dialog = within(await screen.findByRole('dialog'));
    expect(dialog.getByLabelText('This week only')).toBeChecked();
    await user.click(dialog.getByLabelText(label));
    fireEvent.change(dialog.getByLabelText(scope === 'week_only' ? 'Week of' : 'Starts from'), {
      target: { value: chosenDate },
    });
    const file = new File(['workbook'], 'settings.xlsx');
    await user.upload(dialog.getByLabelText('Excel workbook'), file);
    await user.click(dialog.getByRole('button', { name: 'Review changes' }));
    expect(await dialog.findByText(/Relief/)).toBeVisible();
    expect(shifts.previewRosterImport).toHaveBeenCalledWith(file, chosenDate, scope);
    await user.click(dialog.getByRole('button', { name: 'Review publication' }));
    await user.click(dialog.getByRole('button', { name: 'Publish changes' }));
    expect(shifts.publishRosterImport).toHaveBeenCalledWith({
      batch,
      token: 'reviewed',
      exclude_ids: [],
      replace_ids: [],
    });
    expect(await dialog.findByRole('status')).toHaveTextContent('1');
  });

  it('reviews and saves open attendance for the entire week', async () => {
    const user = userEvent.setup();
    renderPlanner();
    await user.click(screen.getByRole('button', { name: 'Day agenda' }));
    await user.click(await screen.findByRole('button', { name: 'Edit shift for Aina' }));
    await user.click(await screen.findByRole('button', { name: 'Edit times for the week' }));
    const dialog = within(await screen.findByRole('dialog'));
    await user.click(await dialog.findByRole('button', { name: 'Use open attendance all week' }));
    await user.click(dialog.getByRole('button', { name: 'Review change' }));
    await user.click(dialog.getByRole('button', { name: 'Save shift' }));
    await waitFor(() =>
      expect(shifts.saveEmployeeShifts).toHaveBeenCalledWith('aina', {
        effective_from: today,
        days: Array.from({ length: 7 }, (_, day_of_week) => ({ day_of_week, mode: 'open' })),
      }),
    );
  });

  it('starts from the viewed date, applies a template only to selected days, and saves after review', async () => {
    const user = userEvent.setup();
    const overview = vi.mocked(shifts.getShiftOverview).getMockImplementation()!;
    vi.mocked(shifts.saveEmployeeShifts)
      .mockRejectedValueOnce(new Error('Save offline'))
      .mockImplementationOnce(async () => {
        vi.mocked(shifts.getShiftOverview).mockImplementation(async (date) => {
          const result = await overview(date);
          return result.date === chosenDate
            ? {
                ...result,
                employees: [
                  {
                    ...employee,
                    mode: 'work',
                    template_name: 'Late',
                    start_time: '15:00',
                    end_time: '23:00',
                  },
                ],
              }
            : result;
        });
        return detail;
      });
    renderPlanner();
    await user.click(screen.getByRole('button', { name: 'Day agenda' }));
    await screen.findByRole('button', { name: 'Edit shift for Aina' });
    fireEvent.change(screen.getByLabelText('Shifts on'), { target: { value: chosenDate } });
    await user.click(await screen.findByRole('button', { name: 'Edit shift for Aina' }));
    await user.click(await screen.findByRole('button', { name: 'Edit times for the week' }));
    const dialog = within(await screen.findByRole('dialog'));
    expect(await dialog.findByLabelText(/Starts from/)).toHaveValue(chosenDate);
    expect(dialog.getByLabelText('Shift type for Friday')).toHaveValue('off');
    await user.selectOptions(dialog.getByLabelText('Apply template to selected days'), 'late');
    await user.click(dialog.getByRole('checkbox', { name: 'Monday' }));
    await user.click(dialog.getByRole('button', { name: 'Apply' }));
    await user.click(dialog.getByRole('button', { name: 'Review change' }));
    expect(dialog.getByText('15:00–23:00')).toBeVisible();
    expect(shifts.saveEmployeeShifts).not.toHaveBeenCalled();
    await user.click(dialog.getByRole('button', { name: 'Save shift' }));
    await waitFor(() =>
      expect(shifts.saveEmployeeShifts).toHaveBeenCalledWith('aina', {
        effective_from: chosenDate,
        days: expect.arrayContaining([
          {
            day_of_week: 1,
            mode: 'work',
            start_time: '15:00',
            end_time: '23:00',
            grace_minutes: 10,
            shift_template_id: 'late',
          },
          { day_of_week: 5, mode: 'off' },
          { day_of_week: 6, mode: 'default' },
          { day_of_week: 0, mode: 'default' },
        ]),
      }),
    );
    expect(await dialog.findByRole('alert')).toHaveTextContent('Save offline');
    await user.click(dialog.getByRole('button', { name: 'Save shift' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(await within(screen.getAllByRole('list')[0]).findByText('15:00–23:00')).toBeVisible();
  });

  it('navigates the weekly roster and opens the date of a shift cell', async () => {
    const user = userEvent.setup();
    renderPlanner();
    const table = await screen.findByRole('table');
    expect(within(table).getAllByRole('columnheader')).toHaveLength(8);
    expect(within(table).getByRole('button', { name: /Aina.*Sunday.*09:00–18:00/ })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Next week' }));
    const cells = await screen.findAllByRole('button', { name: /Aina.*22:00–07:00/ });
    expect(cells).toHaveLength(7);
    await user.click(cells[1]);
    const dialog = within(await screen.findByRole('dialog'));
    expect(dialog.getByRole('radio', { name: 'This day' })).toBeChecked();
    await user.click(dialog.getByRole('button', { name: 'Flexi · Open attendance' }));
    await waitFor(() =>
      expect(shifts.saveEmployeeShifts).toHaveBeenCalledWith('aina', {
        effective_from: chosenDate,
        days: [
          { day_of_week: 0, mode: 'default' },
          { day_of_week: 1, mode: 'default' },
          { day_of_week: 2, mode: 'open' },
          { day_of_week: 3, mode: 'default' },
          { day_of_week: 4, mode: 'default' },
          { day_of_week: 5, mode: 'off' },
          { day_of_week: 6, mode: 'default' },
        ],
      }),
    );
  });

  it('applies one template from the clicked day through Sunday', async () => {
    const user = userEvent.setup();
    renderPlanner();
    await user.click(screen.getByRole('button', { name: 'Next week' }));
    const cells = await screen.findAllByRole('button', { name: /Aina.*22:00–07:00/ });
    await user.click(cells[1]);
    const dialog = within(await screen.findByRole('dialog'));
    await user.click(dialog.getByRole('radio', { name: 'Rest of this week' }));
    await user.click(dialog.getByRole('button', { name: /Late/ }));
    const late = {
      mode: 'work',
      start_time: '15:00',
      end_time: '23:00',
      grace_minutes: 10,
      shift_template_id: 'late',
    };
    await waitFor(() =>
      expect(shifts.saveEmployeeShifts).toHaveBeenCalledWith('aina', {
        effective_from: chosenDate,
        days: [
          { day_of_week: 0, ...late },
          { day_of_week: 1, mode: 'default' },
          { day_of_week: 2, ...late },
          { day_of_week: 3, ...late },
          { day_of_week: 4, ...late },
          { day_of_week: 5, ...late },
          { day_of_week: 6, ...late },
        ],
      }),
    );
  });

  it('uses the destination version for weekdays the manager did not edit', async () => {
    const user = userEvent.setup();
    renderPlanner();
    await user.click(screen.getByRole('button', { name: 'Day agenda' }));
    await screen.findByRole('button', { name: 'Edit shift for Aina' });
    fireEvent.change(screen.getByLabelText('Shifts on'), { target: { value: chosenDate } });
    await user.click(await screen.findByRole('button', { name: 'Edit shift for Aina' }));
    await user.click(await screen.findByRole('button', { name: 'Edit times for the week' }));
    const effectiveDate = await screen.findByLabelText(/Starts from/);
    await user.selectOptions(screen.getByLabelText('Shift type for Monday'), 'off');
    fireEvent.change(effectiveDate, { target: { value: '2026-12-14' } });
    expect(screen.getByLabelText('Shift type for Monday')).toHaveValue('off');
    expect(screen.getByLabelText('Shift type for Friday')).toHaveValue('default');
    await user.click(screen.getByRole('button', { name: 'Review change' }));
    expect(
      screen.getByText('Saving replaces the schedule already set for this date.'),
    ).toBeVisible();
  });

  it('uses the day agenda on mobile and opens past dates read-only', async () => {
    vi.stubGlobal(
      'matchMedia',
      vi.fn().mockReturnValue({
        matches: false,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      }),
    );
    const user = userEvent.setup();
    renderPlanner();
    await screen.findByRole('button', { name: 'Edit shift for Aina' });
    expect(screen.queryByRole('button', { name: 'Team week' })).toBeNull();
    expect(shifts.getShiftOverview).toHaveBeenCalledTimes(1);
    expect(shifts.getWeekRoster).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Previous day' }));
    await user.click(await screen.findByRole('button', { name: 'Edit shift for Aina' }));
    const dialog = within(await screen.findByRole('dialog'));
    expect(await dialog.findByRole('columnheader', { name: 'Existing schedule' })).toBeVisible();
    expect(dialog.queryByRole('button', { name: 'Review change' })).toBeNull();
    expect(shifts.saveEmployeeShifts).not.toHaveBeenCalled();
  });

  it('sets a day off for the clicked date without changing later weeks', async () => {
    const user = userEvent.setup();
    renderPlanner();
    await user.click(screen.getByRole('button', { name: 'Next week' }));
    const cells = await screen.findAllByRole('button', { name: /Aina.*22:00–07:00/ });
    await user.click(cells[1]);
    const dialog = within(await screen.findByRole('dialog'));
    await user.click(dialog.getByRole('button', { name: /Off on .+ only/ }));
    await waitFor(() =>
      expect(shifts.setShiftOffDays).toHaveBeenCalledWith({
        date: chosenDate,
        employee_ids: ['aina'],
        off: true,
      }),
    );
    expect(shifts.saveEmployeeShifts).not.toHaveBeenCalled();
  });

  it('puts a one-date off back on the usual shift', async () => {
    vi.mocked(shifts.getShiftOverview).mockImplementation(async (date = today) => ({
      date,
      company_default: detail.company_default,
      employees: [
        date === chosenDate
          ? {
              ...employee,
              mode: 'off',
              off_once: true,
              start_time: null,
              end_time: null,
              grace_minutes: null,
            }
          : date >= '2026-12-07'
            ? {
                ...employee,
                mode: 'work',
                start_time: '22:00',
                end_time: '07:00',
                template_name: 'Night',
              }
            : employee,
      ],
    }));
    const user = userEvent.setup();
    renderPlanner();
    await user.click(screen.getByRole('button', { name: 'Next week' }));
    await user.click(await screen.findByRole('button', { name: /Aina.*This date/ }));
    const dialog = within(await screen.findByRole('dialog'));
    await user.click(dialog.getByRole('button', { name: 'Back on usual shift' }));
    await waitFor(() =>
      expect(shifts.setShiftOffDays).toHaveBeenCalledWith({
        date: chosenDate,
        employee_ids: ['aina'],
        off: false,
      }),
    );
  });

  it('shows EA 1955 warning badges and daily coverage in weekly roster', async () => {
    const startMs = Date.parse('2026-11-30T00:00:00Z');
    const weekDays = Array.from({ length: 7 }, (_, i) =>
      new Date(startMs + i * 86_400_000).toISOString().slice(0, 10),
    );
    vi.mocked(shifts.getWeekRoster).mockResolvedValue({
      start_date: weekDays[0],
      end_date: weekDays[6],
      today,
      company_default: detail.company_default,
      employees: [
        {
          employee_id: 'aina',
          full_name: 'Aina',
          employee_number: 'E01',
          department: 'Reception',
          has_own_schedule: true,
          current_effective_from: '2026-11-30',
          next_effective_from: null,
          weekly_scheduled_minutes: 3360,
          rest_days_count: 0,
          monthly_ot_minutes: 0,
          warnings: [
            {
              code: 'weekly_hours_exceeded',
              severity: 'critical',
              date: null,
              details: { scheduled_minutes: 3360 },
            },
            { code: 'no_weekly_rest_day', severity: 'warning', date: null, details: {} },
          ],
          days: weekDays.map((d) => ({
            date: d,
            day_of_week: new Date(`${d}T00:00:00Z`).getUTCDay(),
            mode: 'work',
            start_time: '09:00',
            end_time: '18:00',
            grace_minutes: 15,
            unpaid_break_minutes: 60,
            shift_template_id: 'morn',
            template_name: 'Morning',
            scheduled_minutes: 480,
            off_once: false,
            has_date_override: d === '2026-12-01',
            is_holiday: false,
            holiday_name: null,
            on_leave: false,
            leave_type_name: null,
            leave_status: null,
          })),
        },
      ],
      daily_coverage: weekDays.map((d) => ({
        date: d,
        scheduled_count: 1,
        off_count: 0,
        leave_count: 0,
        is_holiday: false,
        holiday_name: null,
        by_template: [{ template_id: 'morn', template_name: 'Morning', count: 1 }],
      })),
    });

    renderPlanner();
    const table = await screen.findByRole('table');
    expect(within(table).getByText(/56h scheduled/i)).toBeVisible();
    expect(within(table).getByText(/no weekly rest day/i)).toBeVisible();
    expect(within(table).getByText('Daily Coverage')).toBeVisible();
    expect(within(table).getAllByText('1 scheduled').length).toBeGreaterThanOrEqual(7);
    expect(within(table).getByText('Date override')).toBeVisible();
  });

  it('applies a template to this date only via setDatedShifts and copies previous week', async () => {
    vi.stubGlobal(
      'confirm',
      vi.fn(() => true),
    );
    const user = userEvent.setup();
    renderPlanner();

    const table = await screen.findByRole('table');
    const sundayCell = within(table).getByRole('button', { name: /Aina.*Sunday.*09:00–18:00/ });
    await user.click(sundayCell);
    const dialog = within(await screen.findByRole('dialog'));
    await user.click(dialog.getByRole('radio', { name: 'This date only' }));
    await user.click(dialog.getByRole('button', { name: /Late/ }));

    await waitFor(() =>
      expect(shifts.setDatedShifts).toHaveBeenCalledWith({
        date: '2026-12-06',
        employee_ids: ['aina'],
        mode: 'work',
        shift_template_id: 'late',
        start_time: '15:00',
        end_time: '23:00',
        grace_minutes: 10,
      }),
    );

    await user.click(screen.getByRole('button', { name: 'Copy previous week' }));
    await waitFor(() =>
      expect(shifts.copyPreviousWeek).toHaveBeenCalledWith({
        source_start_date: '2026-11-23',
        target_start_date: '2026-11-30',
      }),
    );
  });

  it('offers the Duty Roster template and lets the admin match roster names', async () => {
    const user = userEvent.setup();
    vi.mocked(shifts.downloadRosterTemplate).mockResolvedValue(new Blob(['x']));
    const staff = [
      { employee_id: 'morgan', full_name: 'Marshal Morgan Anak Majang', employee_number: 'EMP08' },
      { employee_id: 'siow', full_name: 'Siow Sing Mee', employee_number: 'EMP01' },
    ];
    const duty = {
      week_start: '2026-12-28',
      week_end: '2027-01-03',
      names: [
        { name: 'Siow', status: 'matched' as const, employee_id: 'siow', candidates: [] },
        { name: 'Morgn', status: 'unmatched' as const, employee_id: null, candidates: [] },
      ],
      skipped: [{ name: 'Morgn', reason: 'unmatched', date: null, detail: '' }],
      notes: [{ name: 'Siow', date: '2026-12-31', text: 'OFF' }],
      staff,
    };
    vi.mocked(shifts.previewRosterImport).mockResolvedValue({
      batch: {
        effective_from: '2026-12-30',
        scope: 'week_only',
        rows: [],
        settings: [],
        duty_roster: {
          week_start: '2026-12-28',
          week_end: '2027-01-03',
          past_dates: [],
          name_choices: [],
          notes: [],
          unreadable: [],
        },
      },
      staff: [staff[1]],
      preview: { token: 'reviewed', employees: [], company_default: null },
      setting_changes: [],
      duty_roster: duty,
    });
    renderPlanner();
    await user.click(await screen.findByRole('button', { name: 'Import Excel roster' }));
    const dialog = within(await screen.findByRole('dialog'));
    expect(dialog.getByText(/Duty Roster layout/)).toBeVisible();
    fireEvent.change(dialog.getByLabelText('Week of'), { target: { value: chosenDate } });
    await user.click(dialog.getByRole('button', { name: 'Download Duty Roster template' }));
    expect(shifts.downloadRosterTemplate).toHaveBeenCalledWith(chosenDate, 'duty_roster');
    const file = new File(['workbook'], 'duty.xlsx');
    await user.upload(dialog.getByLabelText('Excel workbook'), file);
    await user.click(dialog.getByRole('button', { name: 'Review changes' }));
    expect(await dialog.findByText(/Duty Roster format detected/)).toBeVisible();
    expect(dialog.getByText('Not imported')).toBeVisible();
    await user.selectOptions(dialog.getByLabelText(/Morgn/), 'morgan');
    await waitFor(() =>
      expect(shifts.previewRosterImport).toHaveBeenLastCalledWith(file, chosenDate, 'week_only', [
        { name: 'Morgn', employee_id: 'morgan' },
      ]),
    );
  });
});
