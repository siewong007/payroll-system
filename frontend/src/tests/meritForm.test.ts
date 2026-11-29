import { describe, expect, it } from 'vitest';
import { appliedPoints, dateInMonth, monthDateRange, quantityLimit } from '@/pages/merit/meritForm';

describe('merit form bounds', () => {
  it('uses the last calendar day of the month, including a leap day', () => {
    expect(monthDateRange('2026-11')).toEqual({ min: '2026-11-01', max: '2026-11-30' });
    expect(monthDateRange('2024-02')).toEqual({ min: '2024-02-01', max: '2024-02-29' });
    expect(monthDateRange('2026-13')).toBeNull();
  });

  it('accepts only a date inside that month', () => {
    expect(dateInMonth('2026-11-29', '2026-11')).toBe(true);
    expect(dateInMonth('2026-12-01', '2026-11')).toBe(false);
    expect(dateInMonth('2026-11-31', '2026-11')).toBe(false);
  });

  it('matches the server quantity limits and refuses a zero total', () => {
    expect(quantityLimit('fixed')).toBe(99);
    expect(quantityLimit('per_minute')).toBe(1440);
    expect(appliedPoints(-1, '40', 'per_minute')).toEqual({ quantity: 40, total: -40 });
    expect(appliedPoints(2, '3', 'fixed')).toEqual({ quantity: 3, total: 6 });
    expect(appliedPoints(2, '0', 'fixed')).toBeNull();
    expect(appliedPoints(2, '100', 'fixed')).toBeNull();
    expect(appliedPoints(-1, '1441', 'per_minute')).toBeNull();
    expect(appliedPoints(-1, '1.5', 'per_minute')).toBeNull();
    expect(appliedPoints(-1, '', 'per_minute')).toBeNull();
  });
});
