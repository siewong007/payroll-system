import { createRef } from 'react';
import { act, renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const decoderMocks = vi.hoisted(() => ({
  decodeQrRgba: vi.fn(),
  decodeQrBitmap: vi.fn(),
}));

vi.mock('@/wasm/qrDecoder', () => ({
  decodeQrRgba: decoderMocks.decodeQrRgba,
  decodeQrBitmap: decoderMocks.decodeQrBitmap,
}));

import { useQrCameraScanner } from '@/hooks/useQrCameraScanner';

function makeMockVideoRef() {
  const ref = createRef<HTMLVideoElement>();
  const video = {
    srcObject: null as MediaStream | null,
    videoWidth: 640,
    videoHeight: 480,
    play: vi.fn(async () => undefined),
  } as unknown as HTMLVideoElement;
  ref.current = video;
  return { ref, video };
}

function makeMockStream() {
  const track = {
    stop: vi.fn(),
    getCapabilities: vi.fn(() => ({ torch: true })),
    applyConstraints: vi.fn(async () => undefined),
  };
  const stream = {
    getTracks: () => [track],
    getVideoTracks: () => [track],
  } as unknown as MediaStream;
  return { stream, track };
}

function mockCanvasRgba(edge = 346) {
  const rgba = new Uint8ClampedArray(edge * edge * 4).fill(200);
  const fakeCtx = {
    drawImage: vi.fn(),
    getImageData: vi.fn(() => ({ data: rgba })),
  };
  const origCreateElement = document.createElement.bind(document);
  vi.spyOn(document, 'createElement').mockImplementation((tag: string) => {
    if (tag === 'canvas') {
      return {
        width: 0,
        height: 0,
        getContext: () => fakeCtx,
      } as unknown as HTMLCanvasElement;
    }
    return origCreateElement(tag);
  });
}

describe('useQrCameraScanner', () => {
  beforeEach(() => {
    decoderMocks.decodeQrRgba.mockReset();
    decoderMocks.decodeQrBitmap.mockReset();
    vi.stubGlobal('Worker', class {});
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('uses native BarcodeDetector fast-path without invoking WASM decoder', async () => {
    vi.useFakeTimers();
    const { stream } = makeMockStream();
    const getUserMedia = vi.fn(async () => stream);
    vi.stubGlobal('navigator', { mediaDevices: { getUserMedia } });

    const detect = vi.fn(async () => [{ rawValue: 'native-token-123' }]);
    class MockBarcodeDetector {
      static getSupportedFormats = vi.fn(async () => ['qr_code']);
      detect = detect;
    }
    vi.stubGlobal('BarcodeDetector', MockBarcodeDetector);

    const { ref } = makeMockVideoRef();
    const onDecoded = vi.fn();
    const onReady = vi.fn();

    const { result } = renderHook(() =>
      useQrCameraScanner({
        enabled: true,
        facingMode: 'environment',
        videoRef: ref,
        onDecoded,
        onReady,
        fps: 10,
      }),
    );

    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(result.current.phase).toBe('scanning');
    expect(onReady).toHaveBeenCalledTimes(1);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(110);
      await Promise.resolve();
    });

    expect(detect).toHaveBeenCalledTimes(1);
    expect(onDecoded).toHaveBeenCalledWith('native-token-123');
    expect(decoderMocks.decodeQrRgba).not.toHaveBeenCalled();
  });

  it('falls back to WASM worker with in-flight backpressure and respects paused flag', async () => {
    vi.useFakeTimers();
    const { stream } = makeMockStream();
    vi.stubGlobal('navigator', {
      mediaDevices: { getUserMedia: vi.fn(async () => stream) },
    });
    vi.stubGlobal('BarcodeDetector', undefined);
    mockCanvasRgba(346);

    let resolveDecode!: (value: string | null) => void;
    decoderMocks.decodeQrRgba.mockImplementation(
      () =>
        new Promise<string | null>((resolve) => {
          resolveDecode = resolve;
        }),
    );

    const { ref } = makeMockVideoRef();
    const onDecoded = vi.fn();

    const { rerender } = renderHook(
      ({ paused }: { paused: boolean }) =>
        useQrCameraScanner({
          enabled: true,
          paused,
          facingMode: 'user',
          videoRef: ref,
          onDecoded,
          fps: 10,
        }),
      { initialProps: { paused: false } },
    );

    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(110);
    });
    expect(decoderMocks.decodeQrRgba).toHaveBeenCalledTimes(1);

    // Next ticks while previous frame is still decoding must be dropped (backpressure)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(250);
    });
    expect(decoderMocks.decodeQrRgba).toHaveBeenCalledTimes(1);

    await act(async () => {
      resolveDecode('wasm-token-xyz');
      await Promise.resolve();
    });

    expect(onDecoded).toHaveBeenCalledWith('wasm-token-xyz');

    rerender({ paused: true });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    expect(decoderMocks.decodeQrRgba).toHaveBeenCalledTimes(1);
  });

  it('fails cleanly when neither BarcodeDetector nor Worker is available and after repeated WASM errors', async () => {
    const { stream, track } = makeMockStream();
    vi.stubGlobal('navigator', { mediaDevices: { getUserMedia: vi.fn(async () => stream) } });
    vi.stubGlobal('BarcodeDetector', undefined);
    vi.stubGlobal('Worker', undefined);

    const onError = vi.fn();
    const { ref } = makeMockVideoRef();
    const { result } = renderHook(() =>
      useQrCameraScanner({
        enabled: true,
        facingMode: 'environment',
        videoRef: ref,
        onDecoded: vi.fn(),
        onError,
      }),
    );

    await waitFor(() => expect(result.current.phase).toBe('failed'));
    expect(onError).toHaveBeenCalledTimes(1);
    expect(track.stop).toHaveBeenCalledTimes(1);

    // Repeated WASM failures transition to failed instead of looping forever
    vi.useFakeTimers();
    const warnSpy = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { stream: s2, track: t2 } = makeMockStream();
    vi.stubGlobal('Worker', class {});
    vi.stubGlobal('navigator', { mediaDevices: { getUserMedia: vi.fn(async () => s2) } });
    mockCanvasRgba(346);
    decoderMocks.decodeQrRgba.mockRejectedValue(new Error('wasm load failed'));

    const onError2 = vi.fn();
    const { ref: ref2 } = makeMockVideoRef();
    const hook2 = renderHook(() =>
      useQrCameraScanner({
        enabled: true,
        facingMode: 'environment',
        videoRef: ref2,
        onDecoded: vi.fn(),
        onError: onError2,
        fps: 10,
      }),
    );

    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    for (let i = 0; i < 6; i += 1) {
      await act(async () => {
        await vi.advanceTimersByTimeAsync(110);
        await Promise.resolve();
      });
    }

    expect(hook2.result.current.phase).toBe('failed');
    expect(onError2).toHaveBeenCalledTimes(1);
    expect(t2.stop).toHaveBeenCalledTimes(1);
    expect(warnSpy).toHaveBeenCalledTimes(1);
  });

  it('falls back to WASM when native BarcodeDetector throws repeatedly', async () => {
    vi.useFakeTimers();
    const warnSpy = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { stream } = makeMockStream();
    vi.stubGlobal('navigator', { mediaDevices: { getUserMedia: vi.fn(async () => stream) } });
    mockCanvasRgba(346);
    decoderMocks.decodeQrRgba.mockResolvedValue('recovered-via-wasm');

    const detect = vi.fn(async () => {
      throw new Error('detector broken');
    });
    class BrokenBarcodeDetector {
      static getSupportedFormats = vi.fn(async () => ['qr_code']);
      detect = detect;
    }
    vi.stubGlobal('BarcodeDetector', BrokenBarcodeDetector);

    const { ref } = makeMockVideoRef();
    const onDecoded = vi.fn();
    renderHook(() =>
      useQrCameraScanner({
        enabled: true,
        facingMode: 'environment',
        videoRef: ref,
        onDecoded,
        fps: 10,
      }),
    );

    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    for (let i = 0; i < 4; i += 1) {
      await act(async () => {
        await vi.advanceTimersByTimeAsync(110);
        await Promise.resolve();
      });
    }

    expect(detect).toHaveBeenCalledTimes(3);
    expect(decoderMocks.decodeQrRgba).toHaveBeenCalledTimes(1);
    expect(onDecoded).toHaveBeenCalledWith('recovered-via-wasm');
    expect(warnSpy).toHaveBeenCalledWith('[wasm-fallback] domain=qr op=decode reason=native-detector-error');
  });

  it('stops all media tracks on unmount and reports failed phase on camera error', async () => {
    const { stream, track } = makeMockStream();
    const getUserMedia = vi.fn(async () => stream);
    vi.stubGlobal('navigator', { mediaDevices: { getUserMedia } });
    vi.stubGlobal('BarcodeDetector', undefined);

    const { ref, video } = makeMockVideoRef();
    const { unmount } = renderHook(() =>
      useQrCameraScanner({
        enabled: true,
        facingMode: 'environment',
        videoRef: ref,
        onDecoded: vi.fn(),
      }),
    );

    await waitFor(() => expect(video.srcObject).toBe(stream));
    expect(track.stop).not.toHaveBeenCalled();

    unmount();
    expect(track.stop).toHaveBeenCalledTimes(1);
    expect(video.srcObject).toBeNull();

    vi.stubGlobal('navigator', {
      mediaDevices: { getUserMedia: vi.fn(async () => Promise.reject(new Error('denied'))) },
    });
    const onError = vi.fn();
    const { ref: ref2 } = makeMockVideoRef();
    const { result } = renderHook(() =>
      useQrCameraScanner({
        enabled: true,
        facingMode: 'environment',
        videoRef: ref2,
        onDecoded: vi.fn(),
        onError,
      }),
    );

    await waitFor(() => expect(result.current.phase).toBe('failed'));
    expect(onError).toHaveBeenCalledTimes(1);
  });
});
