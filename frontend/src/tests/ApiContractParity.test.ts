import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

const HTTP_METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE'] as const;
type HttpMethod = (typeof HTTP_METHODS)[number];

const LITERAL_UNIONS: Record<string, string[]> = {
  type: ['epf', 'socso', 'eis', 'pcb', 'lindung-24h', 'hrdf'],
};

function normalizeBackendPath(raw: string): string {
  const withoutQuery = raw.split('?')[0];
  return withoutQuery.replace(/\{[^}]+\}/g, ':param').replace(/\/+$/, '') || '/';
}

function scanBalancedCall(source: string, openParenIdx: number): number {
  let depth = 0;
  let inSingle = false;
  let inDouble = false;
  let inBacktick = false;
  let templateExprDepth = 0;

  for (let i = openParenIdx; i < source.length; i++) {
    const ch = source[i];
    const prev = i > 0 ? source[i - 1] : '';
    if (prev === '\\' && (inSingle || inDouble || inBacktick)) continue;

    if (inSingle) {
      if (ch === "'") inSingle = false;
      continue;
    }
    if (inDouble) {
      if (ch === '"') inDouble = false;
      continue;
    }
    if (inBacktick) {
      if (ch === '$' && source[i + 1] === '{') {
        templateExprDepth++;
        i++;
        continue;
      }
      if (templateExprDepth > 0) {
        if (ch === '{') templateExprDepth++;
        else if (ch === '}') templateExprDepth--;
        continue;
      }
      if (ch === '`') inBacktick = false;
      continue;
    }

    if (ch === "'") {
      inSingle = true;
    } else if (ch === '"') {
      inDouble = true;
    } else if (ch === '`') {
      inBacktick = true;
    } else if (ch === '(') {
      depth++;
    } else if (ch === ')') {
      depth--;
      if (depth === 0) return i;
    }
  }
  return -1;
}

function extractBackendRoutes(): Set<string> {
  const routesDir = path.resolve(__dirname, '../../../backend/src/routes');
  const routeSet = new Set<string>();
  const files = fs.readdirSync(routesDir).filter((f) => f.endsWith('.rs'));

  for (const file of files) {
    const src = fs.readFileSync(path.join(routesDir, file), 'utf8');
    let searchFrom = 0;
    while (true) {
      const idx = src.indexOf('.route(', searchFrom);
      if (idx === -1) break;
      const openIdx = idx + '.route'.length;
      const closeIdx = scanBalancedCall(src, openIdx);
      if (closeIdx === -1) {
        searchFrom = openIdx + 1;
        continue;
      }
      const callBody = src.slice(openIdx + 1, closeIdx);
      const pathMatch = callBody.match(/^\s*"([^"]+)"\s*,([\s\S]+)$/);
      if (pathMatch) {
        const routePath = normalizeBackendPath(pathMatch[1]);
        const handlerExpr = pathMatch[2];
        for (const m of HTTP_METHODS) {
          const re = new RegExp(`\\b${m.toLowerCase()}\\s*\\(`);
          if (re.test(handlerExpr)) {
            routeSet.add(`${m} ${routePath}`);
          }
        }
      }
      searchFrom = closeIdx + 1;
    }
  }
  return routeSet;
}

function expandFrontendUrlTemplate(rawUrl: string): string[] {
  const withoutQuery = rawUrl.split('?')[0];
  let expanded: string[] = [withoutQuery];

  const partialMatches = [...withoutQuery.matchAll(/\$\{([^}]+)\}/g)];
  for (const m of partialMatches) {
    const expr = m[1].trim();
    const token = m[0];
    const isFullSegment =
      withoutQuery === token ||
      withoutQuery.includes(`/${token}/`) ||
      withoutQuery.endsWith(`/${token}`);
    if (!isFullSegment && LITERAL_UNIONS[expr]) {
      const next: string[] = [];
      for (const base of expanded) {
        for (const val of LITERAL_UNIONS[expr]) {
          next.push(base.replace(token, val));
        }
      }
      expanded = next;
    } else {
      expanded = expanded.map((b) => b.replace(token, ':param'));
    }
  }

  return expanded.map((u) => {
    const normalized = u.replace(/\/+$/, '') || '/';
    return normalized.startsWith('/') ? normalized : `/${normalized}`;
  });
}

function extractFrontendCalls(): { file: string; line: number; method: HttpMethod; path: string }[] {
  const apiDir = path.resolve(__dirname, '../api');
  const files = fs.readdirSync(apiDir).filter((f) => f.endsWith('.ts') && f !== 'client.ts');
  const calls: { file: string; line: number; method: HttpMethod; path: string }[] = [];

  for (const file of files) {
    const src = fs.readFileSync(path.join(apiDir, file), 'utf8');
    const re = /\bapi\.(get|post|put|patch|delete)\s*(?:<[\s\S]*?>\s*)?\(/g;
    let match: RegExpExecArray | null;
    while ((match = re.exec(src)) !== null) {
      const method = match[1].toUpperCase() as HttpMethod;
      const openIdx = match.index + match[0].length - 1;
      const closeIdx = scanBalancedCall(src, openIdx);
      if (closeIdx === -1) continue;
      const body = src.slice(openIdx + 1, closeIdx);
      const urlMatch = body.match(/^\s*(['"`])([\s\S]*?)\1/);
      if (!urlMatch) continue;
      const line = src.slice(0, match.index).split('\n').length;
      for (const expandedPath of expandFrontendUrlTemplate(urlMatch[2])) {
        calls.push({ file, line, method, path: expandedPath });
      }
    }
  }
  return calls;
}

describe('Frontend-to-Backend API route contract parity', () => {
  it('matches every frontend API endpoint call against a registered Axum backend route', () => {
    const backendRoutes = extractBackendRoutes();
    const frontendCalls = extractFrontendCalls();

    expect(backendRoutes.size).toBeGreaterThanOrEqual(150);
    expect(frontendCalls.length).toBeGreaterThanOrEqual(200);

    const mismatches = frontendCalls.filter(
      (call) => !backendRoutes.has(`${call.method} ${call.path}`),
    );
    expect(
      mismatches.map((m) => `${m.file}:${m.line} -> ${m.method} ${m.path}`),
      'Unmatched frontend API routes',
    ).toEqual([]);
  });
});
