import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ThemeProvider } from '@/context/ThemeProvider';
import { FestiveAmbientLayer } from '@/components/ui/FestiveAmbientLayer';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import {
  isNotificationStreamLive,
  useNotificationStream,
} from '@/hooks/useNotificationStream';
import { setAccessToken } from '@/api/client';
import { FESTIVE_STORAGE_KEY } from '@/lib/festiveThemes';
import { isServerErrorMapLoaded, preloadServerErrorMap } from '@/lib/serverErrorTranslator';
import { translateServerMessage } from '@/lib/utils';
import { formatDate, formatTime } from '@/pages/attendance/attendanceHelpers';

const originalMatchMedia = window.matchMedia;
const originalFetch = globalThis.fetch;

function createCanvasMock() {
  const grad = { addColorStop: vi.fn() };
  return {
    clearRect: vi.fn(),
    setTransform: vi.fn(),
    save: vi.fn(),
    restore: vi.fn(),
    translate: vi.fn(),
    rotate: vi.fn(),
    beginPath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    quadraticCurveTo: vi.fn(),
    arc: vi.fn(),
    fill: vi.fn(),
    stroke: vi.fn(),
    strokeRect: vi.fn(),
    drawImage: vi.fn(),
    createRadialGradient: vi.fn(() => grad),
  } as unknown as CanvasRenderingContext2D;
}

describe('Performance optimizations', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.removeItem(FESTIVE_STORAGE_KEY);
    localStorage.removeItem('payroll-appearance');
    document.documentElement.classList.remove('dark', 'theme-switching');
    document.documentElement.removeAttribute('data-festive-theme');
  });

  afterEach(() => {
    window.matchMedia = originalMatchMedia;
    globalThis.fetch = originalFetch;
    setAccessToken(null);
    vi.restoreAllMocks();
    document.documentElement.classList.remove('dark', 'theme-switching');
    document.documentElement.removeAttribute('data-festive-theme');
  });

  it('pre-bakes FestiveAmbientLayer offscreen sprites once and blits via drawImage across frames', () => {
    const rafCallbacks: FrameRequestCallback[] = [];
    vi.spyOn(window, 'requestAnimationFrame').mockImplementation((cb) => {
      rafCallbacks.push(cb);
      return rafCallbacks.length;
    });
    vi.spyOn(window, 'cancelAnimationFrame').mockImplementation(() => {});
    window.matchMedia = vi.fn().mockImplementation((query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      addListener: vi.fn(),
      removeListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }));

    const mainCtx = createCanvasMock();
    const offscreenCtx = createCanvasMock();
    const origCreateElement = document.createElement.bind(document);
    let createdCanvases = 0;
    vi.spyOn(document, 'createElement').mockImplementation((tagName: string) => {
      const el = origCreateElement(tagName);
      if (tagName.toLowerCase() === 'canvas') {
        createdCanvases += 1;
        const idx = createdCanvases;
        vi.spyOn(el as HTMLCanvasElement, 'getContext').mockImplementation(() =>
          idx === 1 ? mainCtx : offscreenCtx,
        );
      }
      return el;
    });

    localStorage.setItem(FESTIVE_STORAGE_KEY, 'christmas');
    render(
      <ThemeProvider>
        <FestiveAmbientLayer />
      </ThemeProvider>,
    );

    // 1 main canvas + 3 pre-baked snowball layer sprites
    expect(createdCanvases).toBe(4);
    expect(offscreenCtx.createRadialGradient).toHaveBeenCalledTimes(3);
    expect(mainCtx.createRadialGradient).not.toHaveBeenCalled();

    expect(rafCallbacks.length).toBeGreaterThanOrEqual(1);
    rafCallbacks[0](100);
    rafCallbacks[1](116);

    expect(mainCtx.drawImage).toHaveBeenCalled();
    expect(mainCtx.createRadialGradient).not.toHaveBeenCalled();
    expect(offscreenCtx.createRadialGradient).toHaveBeenCalledTimes(3);
  });

  it('preloads and caches server error map for translateServerMessage', async () => {
    await preloadServerErrorMap();
    expect(isServerErrorMapLoaded()).toBe(true);
    expect(translateServerMessage('Employee number already exists')).toBe(
      'Employee number already exists',
    );
  });

  it('DataTable Schwartzian sort keeps nulls last and display selection toggles cleanly', async () => {
    const user = userEvent.setup();
    interface Row {
      id: string;
      name: string;
      score: number | null;
    }
    const rows: Row[] = [
      { id: '1', name: 'Row 10', score: 20 },
      { id: '2', name: 'Row 2', score: null },
      { id: '3', name: 'Row 1', score: 5 },
    ];
    let extractorCalls = 0;
    const cols: Column<Row>[] = [
      { key: 'name', header: 'Name', render: (r) => r.name, sortValue: (r) => r.name },
      {
        key: 'score',
        header: 'Score',
        render: (r) => (r.score === null ? '—' : String(r.score)),
        sortValue: (r) => {
          extractorCalls += 1;
          return r.score;
        },
      },
    ];
    const onSelectionChange = vi.fn();

    render(
      <DataTable
        columns={cols}
        data={rows}
        selectable
        selectedRowKeys={['1', '2', '3', 'outside-page']}
        onSelectedRowKeysChange={onSelectionChange}
      />,
    );

    await user.click(screen.getByRole('button', { name: /Score/i }));
    // Extractor runs once per row (O(N)) via Schwartzian transform
    expect(extractorCalls).toBe(3);

    const cellsAsc = screen.getAllByRole('row').slice(1).map((r) => r.textContent);
    expect(cellsAsc[0]).toContain('Row 1');
    expect(cellsAsc[1]).toContain('Row 10');
    expect(cellsAsc[2]).toContain('Row 2');

    // Descending still keeps null score last
    await user.click(screen.getByRole('button', { name: /Score/i }));
    const cellsDesc = screen.getAllByRole('row').slice(1).map((r) => r.textContent);
    expect(cellsDesc[0]).toContain('Row 10');
    expect(cellsDesc[1]).toContain('Row 1');
    expect(cellsDesc[2]).toContain('Row 2');

    // Deselect current page preserves selection from other pages
    await user.click(screen.getByRole('checkbox', { name: /Select all/i }));
    expect(onSelectionChange).toHaveBeenCalledWith(['outside-page']);
  });

  it('useMediaQuery shares a single matchMedia listener per query and resets when matchMedia changes', () => {
    const addListenerSpy = vi.fn();
    const removeListenerSpy = vi.fn();
    window.matchMedia = vi.fn().mockImplementation((query: string) => ({
      matches: true,
      media: query,
      onchange: null,
      addEventListener: addListenerSpy,
      removeEventListener: removeListenerSpy,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }));

    function Subscriber({ id }: { id: number }) {
      const matches = useMediaQuery('(min-width: 768px)', false);
      return <span data-testid={`sub-${id}`}>{String(matches)}</span>;
    }

    const { unmount } = render(
      <>
        <Subscriber id={1} />
        <Subscriber id={2} />
        <Subscriber id={3} />
      </>,
    );

    expect(screen.getByTestId('sub-1')).toHaveTextContent('true');
    expect(screen.getByTestId('sub-3')).toHaveTextContent('true');
    expect(addListenerSpy).toHaveBeenCalledTimes(1);

    unmount();
    expect(removeListenerSpy).toHaveBeenCalledTimes(1);

    // Replacing window.matchMedia in a subsequent test sees the new mock immediately
    window.matchMedia = vi.fn().mockImplementation((query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      addListener: vi.fn(),
      removeListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }));

    render(<Subscriber id={4} />);
    expect(screen.getByTestId('sub-4')).toHaveTextContent('false');
  });

  it('caches Intl.DateTimeFormat instances in attendanceHelpers', () => {
    const ctorSpy = vi.spyOn(Intl, 'DateTimeFormat');
    const a = formatTime('2026-12-06T01:30:00Z', 'Asia/Kuala_Lumpur');
    const b = formatTime('2026-12-06T09:45:00Z', 'Asia/Kuala_Lumpur');
    expect(a).toBeTruthy();
    expect(b).toBeTruthy();

    const d1 = formatDate('2026-12-06T01:30:00Z', 'Asia/Kuala_Lumpur');
    const d2 = formatDate('2026-12-07T01:30:00Z', 'Asia/Kuala_Lumpur');
    expect(d1).toBeTruthy();
    expect(d2).toBeTruthy();

    // Only 1 formatter created for time and 1 for date
    expect(ctorSpy).toHaveBeenCalledTimes(2);
  });

  it('tracks live SSE stream state without reconnecting on unrelated renders', async () => {
    expect(isNotificationStreamLive()).toBe(false);
    setAccessToken('tok-test');

    let resolveRead!: (value: { done: boolean; value?: Uint8Array }) => void;
    const reader = {
      read: vi.fn(
        () =>
          new Promise<{ done: boolean; value?: Uint8Array }>((res) => {
            resolveRead = res;
          }),
      ),
    };
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      status: 200,
      body: { getReader: () => reader },
    });
    globalThis.fetch = fetchMock as unknown as typeof fetch;

    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    function StreamHarness({ tick }: { tick: number }) {
      useNotificationStream({ enabled: true, userId: 'u-1', companyId: 'c-1' });
      return <span>{tick}</span>;
    }

    const { rerender, unmount } = render(
      <QueryClientProvider client={client}>
        <StreamHarness tick={1} />
      </QueryClientProvider>,
    );

    await waitFor(() => expect(isNotificationStreamLive()).toBe(true));
    rerender(
      <QueryClientProvider client={client}>
        <StreamHarness tick={2} />
      </QueryClientProvider>,
    );
    expect(fetchMock).toHaveBeenCalledTimes(1);

    resolveRead({ done: true });
    unmount();
    await waitFor(() => expect(isNotificationStreamLive()).toBe(false));
  });
});
