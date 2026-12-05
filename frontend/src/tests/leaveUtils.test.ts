import { describe, expect, it } from 'vitest';
import {
  countWorkingDaysBetween,
  DEFAULT_WORKING_DAYS_OF_WEEK,
  syncLeaveEndDate,
  workingDaysOfWeekFromConfig,
} from '@/pages/portal/leaveUtils';

const NONE = new Set<string>();
const ALL_SEVEN_DAYS = [true, true, true, true, true, true, true];

describe('syncLeaveEndDate', () => {
  it('defaults a blank or earlier end date to the start date', () => {
    expect(syncLeaveEndDate('2026-12-12', '', 'start')).toEqual({
      start: '2026-12-12',
      end: '2026-12-12',
    });
    expect(syncLeaveEndDate('2026-12-13', '2026-12-12', 'start')).toEqual({
      start: '2026-12-13',
      end: '2026-12-13',
    });
    expect(syncLeaveEndDate('2026-12-13', '2026-12-12', 'end')).toEqual({
      start: '2026-12-13',
      end: '2026-12-13',
    });
  });

  it('keeps a later end date so a two-day span stays 12–13 Dec', () => {
    expect(syncLeaveEndDate('2026-12-12', '2026-12-13', 'end')).toEqual({
      start: '2026-12-12',
      end: '2026-12-13',
    });
    expect(syncLeaveEndDate('2026-12-12', '2026-12-13', 'start')).toEqual({
      start: '2026-12-12',
      end: '2026-12-13',
    });
  });
});

describe('countWorkingDaysBetween', () => {
  it('defaults to Monday–Friday, so 12–13 Dec 2026 counts as no days', () => {
    expect(countWorkingDaysBetween('2026-12-12', '2026-12-13', NONE)).toBe(0);
    expect(
      countWorkingDaysBetween('2026-12-12', '2026-12-13', NONE, DEFAULT_WORKING_DAYS_OF_WEEK),
    ).toBe(0);
  });

  it('counts Sat–Sun as two days on a 7-day (hotel) calendar — Siow Sing Mee 12–13 Dec 2026', () => {
    expect(countWorkingDaysBetween('2026-12-12', '2026-12-13', NONE, ALL_SEVEN_DAYS)).toBe(2);
    expect(countWorkingDaysBetween('2026-12-12', '2026-12-12', NONE, ALL_SEVEN_DAYS)).toBe(1);
  });

  it('still excludes public holidays on a 7-day calendar', () => {
    expect(
      countWorkingDaysBetween('2026-12-12', '2026-12-13', new Set(['2026-12-13']), ALL_SEVEN_DAYS),
    ).toBe(1);
  });

  it('builds a Sunday-first week from stored config', () => {
    const week = workingDaysOfWeekFromConfig(
      [0, 1, 2, 3, 4, 5, 6].map((day_of_week) => ({ day_of_week, is_working_day: true })),
    );
    expect(week).toEqual(ALL_SEVEN_DAYS);
    expect(workingDaysOfWeekFromConfig([])).toEqual(DEFAULT_WORKING_DAYS_OF_WEEK);
  });
});
