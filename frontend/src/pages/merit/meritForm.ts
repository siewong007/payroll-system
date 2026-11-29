/** Pure checks for the merit form. The server uses the same bounds. */

export function monthDateRange(month: string): { min: string; max: string } | null {
  const match = /^(\d{4})-(\d{2})$/.exec(month);
  if (!match) return null;
  const year = Number(match[1]);
  const mon = Number(match[2]);
  if (mon < 1 || mon > 12) return null;
  const last = new Date(year, mon, 0).getDate();
  const day = String(last).padStart(2, '0');
  return { min: `${month}-01`, max: `${month}-${day}` };
}

export function dateInMonth(date: string, month: string): boolean {
  const range = monthDateRange(month);
  return range !== null && date >= range.min && date <= range.max;
}

export function quantityLimit(scoreMode: string): number {
  return scoreMode === 'per_minute' ? 1440 : 99;
}

/** Whole quantity inside the server limit, and a total that fits a safe integer. */
export function appliedPoints(
  itemPoints: number,
  quantityRaw: string,
  scoreMode: string,
): { quantity: number; total: number } | null {
  if (!/^\d+$/.test(quantityRaw)) return null;
  const quantity = Number(quantityRaw);
  const max = quantityLimit(scoreMode);
  if (quantity < 1 || quantity > max) return null;
  const total = itemPoints * quantity;
  if (!Number.isSafeInteger(total) || total === 0) return null;
  return { quantity, total };
}

export function formatSigned(points: number): string {
  if (points > 0) return `+${points}`;
  return String(points);
}
