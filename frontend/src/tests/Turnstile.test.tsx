import { createRef } from 'react';
import { act, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TurnstileWidget, type TurnstileWidgetRef } from '@/components/security/TurnstileWidget';
import { useTurnstileWaiter } from '@/hooks/useTurnstileWaiter';

interface MockTurnstileOptions {
  sitekey: string;
  action?: string;
  size?: string;
  theme?: string;
  callback?: (token: string) => void;
  'expired-callback'?: () => void;
  'timeout-callback'?: () => void;
  'error-callback'?: (code?: string) => void;
}

function mockTurnstile(overrides: Partial<NonNullable<Window['turnstile']>> = {}) {
  const api = {
    render: vi.fn((_container: HTMLElement, _options: Record<string, unknown>) => 'widget-1'),
    reset: vi.fn(),
    remove: vi.fn(),
    getResponse: vi.fn(),
    ...overrides,
  };
  window.turnstile = api;
  return api;
}

function getLatestRenderOptions(
  api: { render: NonNullable<Window['turnstile']>['render'] },
  callIndex = 0,
): MockTurnstileOptions {
  const mockedRender = api.render as ReturnType<typeof vi.fn>;
  return mockedRender.mock.calls[callIndex][1] as unknown as MockTurnstileOptions;
}

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllEnvs();
  vi.restoreAllMocks();
  delete window.turnstile;
  document.querySelectorAll('script[data-turnstile-widget]').forEach((s) => s.remove());
});

describe('TurnstileWidget', () => {
  it('renders nothing when the site key is unset', () => {
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', '');
    const { container } = render(<TurnstileWidget onVerify={() => {}} />);
    expect(container.firstChild).toBeNull();
  });

  it('renders directly without calling window.turnstile.ready (which rejects async/defer scripts with 3857)', async () => {
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const api = mockTurnstile({
      ready: vi.fn(() => {
        throw new Error('Cloudflare Turnstile Error 3857: turnstile.ready() cannot be used with async/defer');
      }) as unknown as NonNullable<Window['turnstile']>['render'],
    } as never);
    const onVerify = vi.fn();

    render(<TurnstileWidget onVerify={onVerify} action="login" />);

    await waitFor(() => expect(api.render).toHaveBeenCalledOnce());
    expect((api as unknown as { ready: ReturnType<typeof vi.fn> }).ready).not.toHaveBeenCalled();
    const options = getLatestRenderOptions(api);
    expect(options.sitekey).toBe('test-site-key');
    expect(options.action).toBe('login');

    act(() => {
      options.callback?.('tok-abc');
    });
    expect(onVerify).toHaveBeenCalledWith('tok-abc');
  });

  it('reset() delegates to turnstile.reset and falls back to full retry if reset() throws', async () => {
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    let nextId = 0;
    const api = mockTurnstile({
      render: vi.fn(() => `widget-${++nextId}`),
      reset: vi.fn(() => {
        throw new Error('stale DOM');
      }),
    });
    const ref = createRef<TurnstileWidgetRef>();

    render(<TurnstileWidget onVerify={() => {}} ref={ref} />);
    await waitFor(() => expect(api.render).toHaveBeenCalledTimes(1));

    act(() => {
      ref.current?.reset();
    });

    await waitFor(() => expect(api.render).toHaveBeenCalledTimes(2));
    expect(api.remove).toHaveBeenCalledWith('widget-1');
  });

  it('removes the widget on unmount and ignores stale callbacks from earlier mounts', async () => {
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    let nextId = 0;
    const api = mockTurnstile({
      render: vi.fn(() => `widget-${++nextId}`),
    });
    const onVerify = vi.fn();
    const ref = createRef<TurnstileWidgetRef>();

    const { unmount } = render(<TurnstileWidget onVerify={onVerify} ref={ref} />);
    await waitFor(() => expect(api.render).toHaveBeenCalledTimes(1));
    const firstCallbacks = getLatestRenderOptions(api, 0);

    act(() => {
      ref.current?.retry();
    });
    await waitFor(() => expect(api.render).toHaveBeenCalledTimes(2));

    act(() => {
      firstCallbacks.callback?.('stale-token-from-widget-1');
    });
    expect(onVerify).not.toHaveBeenCalled();

    const secondCallbacks = getLatestRenderOptions(api, 1);
    act(() => {
      secondCallbacks.callback?.('fresh-token-from-widget-2');
    });
    expect(onVerify).toHaveBeenCalledWith('fresh-token-from-widget-2');

    unmount();
    expect(api.remove).toHaveBeenCalledWith('widget-2');
  });

  it('recovers when an orphaned Turnstile script tag exists without window.turnstile', async () => {
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const staleScript = document.createElement('script');
    staleScript.dataset.turnstileWidget = 'true';
    document.head.appendChild(staleScript);

    const api = {
      render: vi.fn().mockReturnValue('widget-recovered'),
      reset: vi.fn(),
      remove: vi.fn(),
      getResponse: vi.fn(),
    };
    const appendSpy = vi.spyOn(document.head, 'appendChild');

    render(<TurnstileWidget onVerify={() => {}} />);

    await waitFor(() => {
      const injected = document.querySelector<HTMLScriptElement>('script[data-turnstile-widget]');
      expect(injected).not.toBeNull();
      expect(injected).not.toBe(staleScript);
    });

    const injected = document.querySelector<HTMLScriptElement>('script[data-turnstile-widget]')!;
    expect(appendSpy).toHaveBeenCalled();
    act(() => {
      window.turnstile = api;
      injected.dispatchEvent(new Event('load'));
    });

    await waitFor(() => expect(api.render).toHaveBeenCalledWith(expect.any(HTMLElement), expect.any(Object)));
  });

  it('shows inline Retry UI on script load failure and recovers without reloading the page', async () => {
    vi.useFakeTimers();
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const onError = vi.fn();
    const api = {
      render: vi.fn().mockReturnValue('widget-retried'),
      reset: vi.fn(),
      remove: vi.fn(),
      getResponse: vi.fn(),
    };

    render(<TurnstileWidget onVerify={() => {}} onError={onError} />);

    // First injection fails.
    const script1 = document.querySelector<HTMLScriptElement>('script[data-turnstile-widget]');
    expect(script1).not.toBeNull();
    await act(async () => {
      script1!.dispatchEvent(new Event('error'));
      await vi.advanceTimersByTimeAsync(260);
    });

    // Automatic second injection also fails -> UI transitions to failed state with Retry button.
    const script2 = document.querySelector<HTMLScriptElement>('script[data-turnstile-widget]');
    expect(script2).not.toBeNull();
    await act(async () => {
      script2!.dispatchEvent(new Event('error'));
    });

    expect(onError).toHaveBeenCalledWith('script_load_failed');
    expect(screen.getByRole('button', { name: /retry verification/i })).toBeInTheDocument();

    // User taps Retry -> re-injects script and renders cleanly.
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: /retry verification/i }));
    });
    const script3 = document.querySelector<HTMLScriptElement>('script[data-turnstile-widget]');
    expect(script3).not.toBeNull();

    await act(async () => {
      window.turnstile = api;
      script3!.dispatchEvent(new Event('load'));
    });

    expect(api.render).toHaveBeenCalledOnce();
    expect(screen.queryByRole('button', { name: /retry verification/i })).not.toBeInTheDocument();
  });

  it('handles SDK render/remove throws gracefully by entering failed state', async () => {
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const onError = vi.fn();
    mockTurnstile({
      render: vi.fn(() => {
        throw new Error('render boom');
      }),
    });

    render(<TurnstileWidget onVerify={() => {}} onError={onError} />);

    await waitFor(() => expect(onError).toHaveBeenCalledWith('render_failed'));
    expect(screen.getByRole('button', { name: /retry verification/i })).toBeInTheDocument();
  });

  it('chooses compact size for containers under 300px and flexible for 300px or wider', async () => {
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const api = mockTurnstile();
    const rectSpy = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
      width: 260,
      height: 0,
      top: 0,
      left: 0,
      bottom: 0,
      right: 260,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });

    const { container, unmount } = render(<TurnstileWidget onVerify={() => {}} />);
    await waitFor(() => expect(api.render).toHaveBeenCalledTimes(1));
    expect(getLatestRenderOptions(api, 0).size).toBe('compact');
    expect(container.querySelector('.min-h-\\[140px\\]')).not.toBeNull();
    unmount();

    rectSpy.mockReturnValue({
      width: 340,
      height: 0,
      top: 0,
      left: 0,
      bottom: 0,
      right: 340,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });
    const { container: wideContainer } = render(<TurnstileWidget onVerify={() => {}} />);
    await waitFor(() => expect(api.render).toHaveBeenCalledTimes(2));
    expect(getLatestRenderOptions(api, 1).size).toBe('flexible');
    expect(wideContainer.querySelector('.w-full.min-h-\\[65px\\]')).not.toBeNull();
  });

  it('retries automatically on visibilitychange when returning to a failed widget', async () => {
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const api = mockTurnstile();

    render(<TurnstileWidget onVerify={() => {}} />);
    await waitFor(() => expect(api.render).toHaveBeenCalledTimes(1));

    const opts = getLatestRenderOptions(api, 0);
    act(() => {
      opts['error-callback']?.('600010');
    });
    expect(screen.getByRole('button', { name: /retry verification/i })).toBeInTheDocument();

    Object.defineProperty(document, 'visibilityState', {
      configurable: true,
      get: () => 'visible',
    });
    act(() => {
      document.dispatchEvent(new Event('visibilitychange'));
    });

    await waitFor(() => expect(api.render).toHaveBeenCalledTimes(2));
  });
});

describe('useTurnstileWaiter', () => {
  it('resolves a token arriving at 8s without resetting the widget', async () => {
    vi.useFakeTimers();
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const api = mockTurnstile();

    const { result } = renderHook(() => useTurnstileWaiter());
    render(<TurnstileWidget ref={result.current.widgetRef} onVerify={result.current.handleVerify} onExpire={result.current.handleExpire} onError={result.current.handleError} />);
    await act(async () => {
      await vi.runOnlyPendingTimersAsync();
    });
    expect(api.render).toHaveBeenCalledOnce();

    let waitPromise!: ReturnType<typeof result.current.waitForToken>;
    act(() => {
      waitPromise = result.current.waitForToken();
    });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(8_000);
    });
    expect(api.reset).not.toHaveBeenCalled();

    const opts = getLatestRenderOptions(api, 0);
    await act(async () => {
      opts.callback?.('tok-8s');
    });

    await expect(waitPromise).resolves.toEqual({ kind: 'verified', token: 'tok-8s' });
    // Single post-consume reset happens after the token was issued.
    expect(api.reset).toHaveBeenCalledTimes(1);
  });

  it('times out at 15s WITHOUT resetting, caches a late 16s token, and consumes it on the next submit', async () => {
    vi.useFakeTimers();
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const api = mockTurnstile();
    const onVerified = vi.fn();

    const { result } = renderHook(() => useTurnstileWaiter({ onVerified }));
    render(
      <TurnstileWidget
        ref={result.current.widgetRef}
        onVerify={result.current.handleVerify}
        onExpire={result.current.handleExpire}
        onError={result.current.handleError}
      />,
    );
    await act(async () => {
      await vi.runOnlyPendingTimersAsync();
    });
    expect(api.render).toHaveBeenCalledOnce();

    let firstWait!: ReturnType<typeof result.current.waitForToken>;
    act(() => {
      firstWait = result.current.waitForToken();
    });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });
    await expect(firstWait).resolves.toEqual({ kind: 'timeout' });
    expect(api.reset).not.toHaveBeenCalled();

    // Token arrives at 16s: cached cleanly and triggers onVerified.
    const opts = getLatestRenderOptions(api, 0);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1_000);
      opts.callback?.('tok-16s');
    });
    expect(onVerified).toHaveBeenCalledOnce();
    expect(api.reset).not.toHaveBeenCalled();

    // Second submit uses the cached token synchronously without restarting the challenge.
    let secondResult!: Awaited<ReturnType<typeof result.current.waitForToken>>;
    await act(async () => {
      secondResult = await result.current.waitForToken();
    });
    expect(secondResult).toEqual({ kind: 'verified', token: 'tok-16s' });
    expect(api.reset).toHaveBeenCalledTimes(1);
  });

  it('evicts cached tokens older than 270s (mobile sleep/resume) and retries the widget', async () => {
    vi.useFakeTimers();
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const api = mockTurnstile();

    const { result } = renderHook(() => useTurnstileWaiter());
    render(
      <TurnstileWidget
        ref={result.current.widgetRef}
        onVerify={result.current.handleVerify}
        onExpire={result.current.handleExpire}
        onError={result.current.handleError}
      />,
    );
    await act(async () => {
      await vi.runOnlyPendingTimersAsync();
    });

    await act(async () => {
      getLatestRenderOptions(api, 0).callback?.('tok-old');
    });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(271_000);
    });

    let waitPromise!: ReturnType<typeof result.current.waitForToken>;
    await act(async () => {
      waitPromise = result.current.waitForToken();
      await vi.advanceTimersByTimeAsync(10);
    });

    // Stale token was discarded and widget remounted via retry().
    expect(api.render).toHaveBeenCalledTimes(2);
    await act(async () => {
      getLatestRenderOptions(api, 1).callback?.('tok-fresh');
    });
    await expect(waitPromise).resolves.toEqual({ kind: 'verified', token: 'tok-fresh' });
  });

  it('waits cleanly instead of restarting when an inline retry is already loading', async () => {
    vi.useFakeTimers();
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const api = mockTurnstile();

    const { result } = renderHook(() => useTurnstileWaiter());
    render(
      <TurnstileWidget
        ref={result.current.widgetRef}
        onVerify={result.current.handleVerify}
        onExpire={result.current.handleExpire}
        onError={result.current.handleError}
      />,
    );
    await act(async () => {
      await vi.runOnlyPendingTimersAsync();
    });

    // Trigger failure then start inline Retry (which puts widget phase back into 'loading').
    act(() => {
      getLatestRenderOptions(api, 0)['error-callback']?.('300030');
    });
    expect(result.current.widgetRef.current?.getPhase?.()).toBe('failed');

    // Simulate script temporarily pending during manual Retry by deleting turnstile and clicking Retry.
    delete window.turnstile;
    act(() => {
      fireEvent.click(screen.getByRole('button', { name: /retry verification/i }));
    });
    expect(result.current.widgetRef.current?.getPhase?.()).toBe('loading');

    const loadScriptCount = document.querySelectorAll('script[data-turnstile-widget]').length;
    let waitPromise!: ReturnType<typeof result.current.waitForToken>;
    act(() => {
      waitPromise = result.current.waitForToken();
    });
    // Must not spawn a duplicate script injection while Retry is already loading.
    expect(document.querySelectorAll('script[data-turnstile-widget]').length).toBe(loadScriptCount);

    await act(async () => {
      window.turnstile = api;
      document.querySelector<HTMLScriptElement>('script[data-turnstile-widget]')!.dispatchEvent(new Event('load'));
      await vi.advanceTimersByTimeAsync(10);
    });

    await act(async () => {
      getLatestRenderOptions(api, 1).callback?.('tok-after-retry');
    });
    await expect(waitPromise).resolves.toEqual({ kind: 'verified', token: 'tok-after-retry' });
  });

  it('settles pending waiters cleanly as cancelled on resetWidget(), replacement wait, and unmount', async () => {
    vi.useFakeTimers();
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    mockTurnstile();

    const { result, unmount } = renderHook(() => useTurnstileWaiter());

    const wait1 = result.current.waitForToken();
    const wait2 = result.current.waitForToken();
    await expect(wait1).resolves.toEqual({ kind: 'cancelled' });

    act(() => {
      result.current.resetWidget();
    });
    await expect(wait2).resolves.toEqual({ kind: 'cancelled' });

    const wait3 = result.current.waitForToken();
    unmount();
    await expect(wait3).resolves.toEqual({ kind: 'cancelled' });
  });

  it('does not lose an obtained token if widgetRef.current.reset throws', async () => {
    vi.useFakeTimers();
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    const api = mockTurnstile({
      reset: vi.fn(() => {
        throw new Error('reset exploded');
      }),
    });

    const { result } = renderHook(() => useTurnstileWaiter());
    render(
      <TurnstileWidget
        ref={result.current.widgetRef}
        onVerify={result.current.handleVerify}
        onExpire={result.current.handleExpire}
        onError={result.current.handleError}
      />,
    );
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    act(() => {
      getLatestRenderOptions(api, 0).callback?.('tok-kept-safe');
    });

    await expect(result.current.waitForToken()).resolves.toEqual({
      kind: 'verified',
      token: 'tok-kept-safe',
    });
  });

  it('surfaces a non-destructive manual Retry button after a 15s silent stall and recovers on click', async () => {
    vi.useFakeTimers();
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');
    let nextId = 0;
    const api = mockTurnstile({
      render: vi.fn(() => `widget-${++nextId}`),
    });

    const { result } = renderHook(() => useTurnstileWaiter());
    render(
      <TurnstileWidget
        ref={result.current.widgetRef}
        onVerify={result.current.handleVerify}
        onExpire={result.current.handleExpire}
        onError={result.current.handleError}
      />,
    );
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10);
    });
    expect(screen.queryByRole('button', { name: /retry verification/i })).not.toBeInTheDocument();

    let waitPromise!: ReturnType<typeof result.current.waitForToken>;
    act(() => {
      waitPromise = result.current.waitForToken();
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });
    await expect(waitPromise).resolves.toEqual({ kind: 'timeout' });
    // Healthy widget container stays visible and non-destructively gains a manual Retry control.
    expect(api.reset).not.toHaveBeenCalled();
    const retryBtn = screen.getByRole('button', { name: /retry verification/i });
    expect(retryBtn).toBeInTheDocument();

    await act(async () => {
      fireEvent.click(retryBtn);
      await vi.advanceTimersByTimeAsync(10);
    });
    expect(api.render).toHaveBeenCalledTimes(2);

    await act(async () => {
      getLatestRenderOptions(api, 1).callback?.('tok-recovered');
    });
    expect(screen.queryByRole('button', { name: /retry verification/i })).not.toBeInTheDocument();
  });

  it('resolves { kind: "failed" } when script fails before or during a wait', async () => {
    vi.useFakeTimers();
    vi.stubEnv('VITE_TURNSTILE_SITE_KEY', 'test-site-key');

    const { result } = renderHook(() => useTurnstileWaiter());
    render(
      <TurnstileWidget
        ref={result.current.widgetRef}
        onVerify={result.current.handleVerify}
        onExpire={result.current.handleExpire}
        onError={result.current.handleError}
      />,
    );

    const waitPromise = result.current.waitForToken();
    const script1 = document.querySelector<HTMLScriptElement>('script[data-turnstile-widget]')!;
    await act(async () => {
      script1.dispatchEvent(new Event('error'));
      await vi.advanceTimersByTimeAsync(260);
    });
    const script2 = document.querySelector<HTMLScriptElement>('script[data-turnstile-widget]')!;
    await act(async () => {
      script2.dispatchEvent(new Event('error'));
    });

    await expect(waitPromise).resolves.toEqual({ kind: 'failed', code: 'script_load_failed' });
  });
});
