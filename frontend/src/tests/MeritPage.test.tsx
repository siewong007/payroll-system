import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import i18n from '@/i18n';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MemoryRouter } from 'react-router';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';
import type { MeritEntry, MeritItem, MeritMonth } from '@/api/merit';
import { monthDateRange } from '@/pages/merit/meritForm';

const meritMocks = vi.hoisted(() => ({
  getMeritItems: vi.fn(),
  getMeritSummary: vi.fn(),
  getMeritEntries: vi.fn(),
  exportMeritCsv: vi.fn(),
  getMeritLateSuggestions: vi.fn(),
  recordMeritEntry: vi.fn(),
  deleteMeritEntry: vi.fn(),
  applyMeritTemplate: vi.fn(),
  createMeritItem: vi.fn(),
  updateMeritItem: vi.fn(),
  removeMeritItem: vi.fn(),
}));

vi.mock('@/api/merit', () => meritMocks);

import { AuthContext } from '@/context/AuthContext';
import { userWithRoles } from './support/permissions';
import { MeritPage } from '@/pages/merit/MeritPage';

function item(partial: Partial<MeritItem> & Pick<MeritItem, 'id' | 'name' | 'points'>): MeritItem {
  return {
    company_id: 'c1',
    department: 'Housekeeping',
    polarity: partial.points < 0 ? 'demerit' : 'merit',
    score_mode: 'fixed',
    guidance: null,
    template_key: null,
    sort_order: 1,
    is_active: true,
    ...partial,
  };
}

const praise = item({
  id: 'i1',
  name: 'Menerima pujian daripada pelanggan',
  template_key: 'hk.m.11',
  points: 3,
  sort_order: 1,
});
const late = item({
  id: 'i2',
  name: 'Datang lewat bekerja',
  template_key: 'hk.d.late',
  points: -1,
  score_mode: 'per_minute',
  polarity: 'demerit',
  guidance: 'Potongan markah dikira mengikut jumlah minit kelewatan',
  sort_order: 2,
});
const desk = item({
  id: 'i3',
  name: 'Menyambut pelanggan dengan senyuman dan mesra',
  template_key: 'rc.m.03',
  points: 2,
  department: 'Receptionist',
  sort_order: 1,
});

const summary: MeritMonth = {
  month: '2026-11',
  base_score: 100,
  rows: [
    {
      employee_id: 'e1',
      employee_number: 'E001',
      full_name: 'Aina Rahman',
      department: 'Housekeeping',
      merit_points: 0,
      demerit_points: 0,
      score: 100,
      band: 'excellent',
    },
  ],
};

function renderPage() {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const user = userWithRoles(['admin']);
  return render(
    <AuthContext.Provider
      value={{
        user,
        token: 'token-1',
        isAuthenticated: true,
        isLoading: false,
        login: vi.fn(),
        completeTwoFactorLogin: vi.fn(),
        logout: vi.fn(),
        setSession: vi.fn(),
        switchCompany: vi.fn(),
      }}
    >
      <QueryClientProvider client={queryClient}>
        <MemoryRouter>
          <ConfirmProvider>
            <MeritPage />
          </ConfirmProvider>
        </MemoryRouter>
      </QueryClientProvider>
    </AuthContext.Provider>,
  );
}

async function openAina() {
  await userEvent.click(await screen.findByRole('button', { name: /Aina Rahman/ }));
}

describe('MeritPage', () => {
  beforeEach(() => {
    Object.values(meritMocks).forEach((mock) => mock.mockReset());
    meritMocks.getMeritItems.mockResolvedValue([praise, late, desk]);
    meritMocks.getMeritSummary.mockResolvedValue(summary);
    meritMocks.getMeritEntries.mockResolvedValue([]);
    meritMocks.recordMeritEntry.mockResolvedValue({ id: 'entry-1' });
    meritMocks.applyMeritTemplate.mockResolvedValue({ items: 71 });
    meritMocks.createMeritItem.mockResolvedValue(praise);
    meritMocks.deleteMeritEntry.mockResolvedValue(undefined);
  });

  it('records a searched item inside the open month and shows the score change', async () => {
    const user = userEvent.setup();
    renderPage();
    await openAina();

    await user.type(screen.getByLabelText('Search items'), 'pujian');
    await user.click(screen.getByRole('button', { name: /Receives praise from a guest/ }));

    const month = (screen.getByLabelText('Month') as HTMLInputElement).value;
    const range = monthDateRange(month)!;
    const date = screen.getByLabelText(/Date/);
    expect(date).toHaveAttribute('min', range.min);
    expect(date).toHaveAttribute('max', range.max);
    expect(screen.getByText('This mark changes the score by +3.')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: /Record a mark/ }));
    await waitFor(() => expect(meritMocks.recordMeritEntry).toHaveBeenCalledTimes(1));
    expect(meritMocks.recordMeritEntry.mock.calls[0][0]).toEqual({
      employee_id: 'e1',
      item_id: 'i1',
      occurred_on: (date as HTMLInputElement).value,
      quantity: 1,
      note: undefined,
    });
    expect((date as HTMLInputElement).value >= range.min).toBe(true);
    expect((date as HTMLInputElement).value <= range.max).toBe(true);
  });

  it('refuses a quantity the server would reject, including per-minute overflow', async () => {
    const user = userEvent.setup();
    renderPage();
    await openAina();
    await user.click(screen.getByRole('button', { name: 'Demerit' }));
    await user.click(screen.getByRole('button', { name: /Arrives late for work/ }));

    const minutes = screen.getByRole('textbox', { name: /Minutes late/ });
    await user.clear(minutes);
    expect(screen.getByRole('button', { name: /Record a mark/ })).toBeDisabled();
    expect(meritMocks.recordMeritEntry).not.toHaveBeenCalled();

    await user.type(minutes, '1441');
    expect(screen.getByRole('alert')).toHaveTextContent('1 to 1440');
    expect(screen.getByRole('button', { name: /Record a mark/ })).toBeDisabled();
    expect(meritMocks.recordMeritEntry).not.toHaveBeenCalled();

    await user.clear(minutes);
    await user.type(minutes, '40');
    expect(screen.getByText('This mark changes the score by -40.')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: /Record a mark/ }));
    await waitFor(() => expect(meritMocks.recordMeritEntry).toHaveBeenCalled());
    expect(meritMocks.recordMeritEntry.mock.calls.at(-1)?.[0]).toEqual(
      expect.objectContaining({
        item_id: 'i2',
        quantity: 40,
      }),
    );
  });

  it('does not record a date typed outside the selected month', async () => {
    const user = userEvent.setup();
    renderPage();
    await openAina();
    await user.click(screen.getByRole('button', { name: /Receives praise from a guest/ }));
    const date = screen.getByLabelText(/Date/);
    fireEvent.change(date, { target: { value: '2020-01-15' } });
    await user.click(screen.getByRole('button', { name: /Record a mark/ }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Pick a date in this month.');
    expect(meritMocks.recordMeritEntry).not.toHaveBeenCalled();
  });

  it('asks before reloading a sheet that would reset edited points', async () => {
    const user = userEvent.setup();
    renderPage();
    await screen.findByRole('button', { name: /Aina Rahman/ });
    await user.click(screen.getByRole('tab', { name: 'Catalog' }));
    await user.click(screen.getByRole('button', { name: 'Load hotel sheet' }));
    const dialog = await screen.findByRole('dialog');
    expect(dialog).toHaveTextContent('per-minute rate');
    await user.keyboard('{Escape}');
    expect(meritMocks.applyMeritTemplate).not.toHaveBeenCalled();

    await user.click(screen.getByRole('button', { name: 'Load hotel sheet' }));
    const confirm = await screen.findByRole('dialog');
    await user.click(within(confirm).getByRole('button', { name: 'Continue' }));
    await waitFor(() => expect(meritMocks.applyMeritTemplate).toHaveBeenCalledTimes(1));
  });

  it('loads the sheet from the empty score panel without a confirm', async () => {
    meritMocks.getMeritItems.mockResolvedValue([]);
    const user = userEvent.setup();
    renderPage();
    await user.click(await screen.findByRole('button', { name: 'Load hotel sheet' }));
    await waitFor(() => expect(meritMocks.applyMeritTemplate).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('keeps a new catalog item inside the point limits', async () => {
    const user = userEvent.setup();
    renderPage();
    await screen.findByRole('button', { name: /Aina Rahman/ });
    await user.click(screen.getByRole('tab', { name: 'Catalog' }));
    await user.click(screen.getByRole('button', { name: 'Add item' }));
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Enter an item name and a department.',
    );
    expect(meritMocks.createMeritItem).not.toHaveBeenCalled();

    const points = screen.getByRole('textbox', { name: /^Points\s*\(required\)/ });
    await user.clear(points);
    await user.type(points, '80');
    await user.type(screen.getByRole('textbox', { name: /^Item/ }), 'Custom praise');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('1 to 50');
    expect(meritMocks.createMeritItem).not.toHaveBeenCalled();

    await user.clear(points);
    await user.type(points, '4');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(meritMocks.createMeritItem).toHaveBeenCalled());
    expect(meritMocks.createMeritItem.mock.calls[0][0]).toEqual({
      department: 'Housekeeping',
      polarity: 'merit',
      name: 'Custom praise',
      score_mode: 'fixed',
      points: 4,
    });
  });

  it('removes a mark only after confirmation', async () => {
    const entry: MeritEntry = {
      id: 'entry-9',
      employee_id: 'e1',
      item_id: 'i1',
      occurred_on: '2026-11-02',
      quantity: 1,
      points_applied: 3,
      note: null,
      item_name: praise.name,
      polarity: 'merit',
      score_mode: 'fixed',
      department: 'Housekeeping',
      employee_name: 'Aina Rahman',
      employee_number: 'E001',
    };
    meritMocks.getMeritEntries.mockResolvedValue([entry]);
    const user = userEvent.setup();
    renderPage();
    await openAina();
    await user.click(await screen.findByRole('button', { name: 'Delete' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(meritMocks.deleteMeritEntry).toHaveBeenCalled());
    expect(meritMocks.deleteMeritEntry.mock.calls[0][0]).toBe('entry-9');
    expect(screen.getAllByText('Receives praise from a guest').length).toBeGreaterThan(0);
  });

  it('shows the Malay sheet line when the language is Malay', async () => {
    await i18n.changeLanguage('ms');
    const view = renderPage();
    await openAina();
    expect(
      await screen.findByRole('button', { name: /Menerima pujian daripada pelanggan/ }),
    ).toBeInTheDocument();
    view.unmount();
    await i18n.changeLanguage('en');
  });

  it('rejects a per-minute rate outside 1 to 60', async () => {
    const user = userEvent.setup();
    renderPage();
    await screen.findByRole('button', { name: /Aina Rahman/ });
    await user.click(screen.getByRole('tab', { name: 'Catalog' }));
    const rate = screen.getByLabelText('Points per minute');
    await user.clear(rate);
    await user.type(rate, '0');
    await user.click(screen.getByRole('button', { name: 'Save rate for Arrives late for work' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('1 to 60');
    expect(meritMocks.updateMeritItem).not.toHaveBeenCalled();

    await user.clear(rate);
    await user.type(rate, '2');
    await user.click(screen.getByRole('button', { name: 'Save rate for Arrives late for work' }));
    await waitFor(() =>
      expect(meritMocks.updateMeritItem).toHaveBeenCalledWith(
        'i2',
        expect.objectContaining({
          points: -2,
          score_mode: 'per_minute',
        }),
      ),
    );
  });
});
