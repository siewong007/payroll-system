import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { AttachmentLink, AttachmentPreview } from '@/components/ui/AttachmentPreview';
import api from '@/api/client';
import { getGoogleAuthorizeUrl } from '@/api/oauth2';
import { buildLetterPreviewSrcDoc } from '@/lib/letterPreview';

describe('SecurityHardening', () => {
  it('blocks javascript: and insecure http: URLs in AttachmentPreview and AttachmentLink', async () => {
    const { container } = render(
      <>
        <AttachmentPreview url="javascript:alert(1)" name="evil.pdf" />
        <AttachmentPreview url="http://example.com/plain.pdf" name="plain.pdf" />
        <AttachmentLink url="http://example.com/plain.pdf">Insecure link</AttachmentLink>
      </>,
    );

    await waitFor(() => expect(screen.queryByRole('status')).not.toBeInTheDocument());
    expect(screen.getByText('evil.pdf')).toBeInTheDocument();
    expect(screen.getAllByText('plain.pdf').length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText('Insecure link').tagName).toBe('SPAN');
    expect(container.querySelector('a')).toBeNull();
    expect(container.querySelector('img')).toBeNull();
  });

  it('allows https: URLs in AttachmentPreview with rel="noopener noreferrer"', async () => {
    render(
      <AttachmentPreview url="https://example.com/receipt.pdf" name="receipt.pdf" />,
    );

    const link = await screen.findByRole('link');
    expect(link).toHaveAttribute('href', 'https://example.com/receipt.pdf');
    expect(link).toHaveAttribute('rel', 'noopener noreferrer');
  });

  it('embeds hash-pinned style CSP and blocks remote images inside letter preview iframe srcDoc', () => {
    const doc = buildLetterPreviewSrcDoc('<p>Hello</p>');
    expect(doc).toContain(
      '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; script-src \'none\'; object-src \'none\'; base-uri \'none\'; form-action \'none\'; style-src \'sha256-x7vUoRQ2a/OAIfwu4ysTZD6MMR1msFWWpvIH/WkIHh4=\'; img-src \'none\';">',
    );
    expect(doc).not.toContain('unsafe-inline');
    expect(doc).toContain('<body><p>Hello</p></body>');
  });

  it('ships hash-pinned style CSP in offline.html', () => {
    const offlinePath = path.resolve(import.meta.dirname, '../../public/offline.html');
    const html = fs.readFileSync(offlinePath, 'utf8');
    expect(html).toContain(
      "default-src 'none'; img-src 'self'; style-src 'sha256-2ne3uzlLXcFuD/fcSItZ2q3fjzFQwMjCGb7SbnBPSS0=';",
    );
  });

  it('keeps Caddy and index.html CSP inline-script hashes synced to the inline script body', () => {
    const indexPath = path.resolve(import.meta.dirname, '../../index.html');
    const caddyPath = path.resolve(import.meta.dirname, '../../../deploy/payrollmy-site.Caddyfile.example');
    const indexHtml = fs.readFileSync(indexPath, 'utf8');
    const caddyConf = fs.readFileSync(caddyPath, 'utf8');

    const match = indexHtml.match(/<script>([\s\S]*?)<\/script>/);
    expect(match).not.toBeNull();
    const digest = createHash('sha256').update(match![1], 'utf8').digest('base64');
    const expectedHash = `'sha256-${digest}'`;

    expect(indexHtml).toContain(expectedHash);
    expect(caddyConf).toContain(expectedHash);
  });

  it('allows wasm-unsafe-eval inside script-src without unsafe-eval or COEP in index.html, Caddyfile CSP, and SW MIME checks', () => {
    const indexPath = path.resolve(import.meta.dirname, '../../index.html');
    const caddyPath = path.resolve(
      import.meta.dirname,
      '../../../deploy/payrollmy-site.Caddyfile.example',
    );
    const swPath = path.resolve(import.meta.dirname, '../../public/sw.js');
    const indexHtml = fs.readFileSync(indexPath, 'utf8');
    const caddyConf = fs.readFileSync(caddyPath, 'utf8');
    const swSource = fs.readFileSync(swPath, 'utf8');

    const indexScriptSrc = indexHtml.match(/script-src\s+([^;]+);/);
    const caddyScriptSrc = caddyConf.match(/script-src\s+([^;]+);/);
    expect(indexScriptSrc?.[1]).toContain("'wasm-unsafe-eval'");
    expect(caddyScriptSrc?.[1]).toContain("'wasm-unsafe-eval'");
    expect(indexHtml).not.toContain("'unsafe-eval'");
    expect(caddyConf).not.toContain("'unsafe-eval'");
    expect(caddyConf).not.toContain('Cross-Origin-Embedder-Policy');
    expect(caddyConf).toContain('application/wasm');
    expect(swSource).toContain("url.pathname.endsWith('.wasm')");
    expect(swSource).toContain("contentType.includes('application/wasm')");
    expect(swSource).toContain('response.status === 200');
  });

  it('rejects untrusted OAuth2 authorize_url destinations returned from server', async () => {
    const postSpy = vi.spyOn(api, 'post');

    postSpy.mockResolvedValueOnce({
      data: { authorize_url: 'https://accounts.google.com/o/oauth2/v2/auth?client_id=abc' },
    });
    await expect(getGoogleAuthorizeUrl()).resolves.toBe(
      'https://accounts.google.com/o/oauth2/v2/auth?client_id=abc',
    );

    for (const badUrl of [
      'https://evil.example/o/oauth2/v2/auth',
      'http://accounts.google.com/o/oauth2/v2/auth',
      'javascript:alert(1)',
      'https://accounts.google.com/signin',
    ]) {
      postSpy.mockResolvedValueOnce({ data: { authorize_url: badUrl } });
      await expect(getGoogleAuthorizeUrl()).rejects.toThrow(/Untrusted OAuth2 authorization URL/);
    }

    postSpy.mockRestore();
  });
});
