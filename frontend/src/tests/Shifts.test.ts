import { describe, expect, it } from 'vitest';
import { hhmm, isOvernight } from '@/api/shifts';

describe('shift time helpers', () => {
  it('trims seconds from API times', () => {
    expect(hhmm('22:00:00')).toBe('22:00');
    expect(hhmm(null)).toBe('');
  });

  it('detects shifts that end the next day', () => {
    expect(isOvernight('22:00:00', '07:00:00')).toBe(true);
    expect(isOvernight('22:00', '22:00')).toBe(true);
    expect(isOvernight('09:00', '18:00')).toBe(false);
    expect(isOvernight(null, '18:00')).toBe(false);
  });
});
