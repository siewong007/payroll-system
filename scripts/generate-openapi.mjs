#!/usr/bin/env node
/**
 * Zero-dependency OpenAPI 3.1.0 generator derived directly from `backend/src/routes/*.rs`.
 * Outputs sorted paths and operations to `docs/openapi.json`.
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, '..');

function readApiVersion() {
  const cargoPath = path.join(ROOT, 'backend', 'Cargo.toml');
  const raw = fs.readFileSync(cargoPath, 'utf8');
  const match = raw.match(/^version\s*=\s*"([^"]+)"/m);
  return match ? match[1] : '0.2.0';
}

function isPublicRoute(apiPath) {
  if (apiPath === '/api/health' || apiPath === '/api/health/ready') return true;
  if (
    apiPath === '/api/auth/login' ||
    apiPath === '/api/auth/login/code' ||
    apiPath === '/api/auth/2fa/verify' ||
    apiPath === '/api/auth/forgot-password' ||
    apiPath === '/api/auth/reset-password' ||
    apiPath === '/api/auth/refresh'
  ) {
    return true;
  }
  if (apiPath.startsWith('/api/auth/oauth2/')) return true;
  if (
    apiPath === '/api/auth/passkey/check' ||
    apiPath.startsWith('/api/auth/passkey/discoverable/')
  ) {
    return true;
  }
  if (apiPath.startsWith('/api/attendance/kiosk/')) return true;
  return false;
}

function tagForPath(apiPath) {
  const stripped = apiPath.replace(/^\/api\//, '');
  const seg = stripped.split('/')[0] || 'general';
  if (seg === 'auth') return 'Auth';
  if (seg === 'health') return 'Health';
  if (seg === 'admin') return 'Admin';
  if (seg === 'employees' || seg === 'pay-components') return 'Employees';
  if (seg === 'payroll') return 'Payroll';
  if (
    seg === 'attendance' ||
    seg === 'work-schedules' ||
    seg === 'shift-templates' ||
    seg === 'employee-shifts' ||
    seg === 'geofence'
  ) {
    return 'Attendance & Shifts';
  }
  if (seg === 'portal' || seg === 'notifications' || seg === 'uploads' || seg === 'dashboard') {
    return 'Portal & Notifications';
  }
  if (seg === 'approvals') return 'Approvals';
  if (seg === 'merit') return 'Merit';
  if (seg === 'reports') return 'Reports';
  if (seg === 'teams') return 'Teams';
  if (seg === 'calendar' || seg === 'holidays') return 'Calendar';
  if (seg === 'documents' || seg === 'letters') return 'Documents & Letters';
  return seg.charAt(0).toUpperCase() + seg.slice(1);
}

function extractBalancedParen(str, openParenIndex) {
  let depth = 0;
  let inString = false;
  let escaped = false;
  for (let i = openParenIndex; i < str.length; i += 1) {
    const ch = str[i];
    if (inString) {
      if (escaped) {
        escaped = false;
      } else if (ch === '\\') {
        escaped = true;
      } else if (ch === '"') {
        inString = false;
      }
      continue;
    }
    if (ch === '"') {
      inString = true;
    } else if (ch === '(') {
      depth += 1;
    } else if (ch === ')') {
      depth -= 1;
      if (depth === 0) {
        return str.slice(openParenIndex + 1, i);
      }
    }
  }
  return '';
}

function parseMethodsAndHandlers(expr) {
  const ops = [];
  const methodRegex = /\b(get|post|put|delete|patch)\s*\(\s*([^)]+)\)/g;
  let m;
  while ((m = methodRegex.exec(expr)) !== null) {
    ops.push({
      method: m[1].toLowerCase(),
      handler: m[2].trim().replace(/\s+/g, ' '),
    });
  }
  return ops;
}

function parseRoutes() {
  const routesDir = path.join(ROOT, 'backend', 'src', 'routes');
  const files = fs
    .readdirSync(routesDir)
    .filter((f) => f.endsWith('.rs'))
    .sort();

  const paths = new Map();

  for (const file of files) {
    const src = fs.readFileSync(path.join(routesDir, file), 'utf8');
    let idx = 0;
    while (true) {
      const marker = src.indexOf('.route(', idx);
      if (marker === -1) break;
      const openIdx = marker + '.route'.length;
      const inner = extractBalancedParen(src, openIdx);
      idx = openIdx + inner.length + 1;
      if (!inner) continue;

      const pathMatch = inner.match(/^\s*"([^"]+)"\s*,([\s\S]*)$/);
      if (!pathMatch) continue;
      const rawRoutePath = pathMatch[1];
      const handlerExpr = pathMatch[2];
      const fullPath = rawRoutePath.startsWith('/api/')
        ? rawRoutePath
        : rawRoutePath.startsWith('/')
          ? `/api${rawRoutePath}`
          : `/api/${rawRoutePath}`;

      const ops = parseMethodsAndHandlers(handlerExpr);
      if (ops.length === 0) continue;

      if (!paths.has(fullPath)) {
        paths.set(fullPath, {});
      }
      const pathEntry = paths.get(fullPath);

      const paramNames = [];
      const paramRegex = /\{([^}]+)\}/g;
      let pm;
      while ((pm = paramRegex.exec(fullPath)) !== null) {
        if (!paramNames.includes(pm[1])) paramNames.push(pm[1]);
      }

      const publicRoute = isPublicRoute(fullPath);
      const tag = tagForPath(fullPath);

      for (const { method, handler } of ops) {
        const cleanHandler = handler.includes('||') ? 'healthCheck' : handler;
        const operationId = `${method}_${fullPath
          .replace(/^\/api\//, '')
          .replace(/[^a-zA-Z0-9]+/g, '_')
          .replace(/^_+|_+$/g, '')}`;

        const opObj = {
          tags: [tag],
          operationId,
          summary: `${method.toUpperCase()} ${fullPath}`,
          description: `Handler: \`${cleanHandler}\` (${file})`,
          responses: {
            200: { description: 'Success' },
            ...(publicRoute
              ? {}
              : {
                  401: { description: 'Unauthorized' },
                  403: { description: 'Forbidden' },
                }),
          },
        };
        if (paramNames.length > 0) {
          opObj.parameters = paramNames.map((name) => ({
            name,
            in: 'path',
            required: true,
            schema: { type: name.endsWith('id') || name === 'id' ? 'string' : 'string' },
          }));
        }
        if (publicRoute) {
          opObj.security = [];
        }
        pathEntry[method] = opObj;
      }
    }
  }

  return paths;
}

function main() {
  const version = readApiVersion();
  const routes = parseRoutes();
  const sortedPaths = {};
  let operationCount = 0;

  for (const key of Array.from(routes.keys()).sort()) {
    const ops = routes.get(key);
    const orderedOps = {};
    for (const m of ['get', 'post', 'put', 'patch', 'delete']) {
      if (ops[m]) {
        orderedOps[m] = ops[m];
        operationCount += 1;
      }
    }
    sortedPaths[key] = orderedOps;
  }

  const doc = {
    openapi: '3.1.0',
    info: {
      title: 'PayrollMY Enterprise HR & Payroll API',
      version,
      description:
        'Generated OpenAPI specification derived from Axum route definitions in backend/src/routes/*.rs.',
    },
    servers: [
      {
        url: '/',
        description: 'Same-origin API server',
      },
    ],
    security: [{ bearerAuth: [] }],
    components: {
      securitySchemes: {
        bearerAuth: {
          type: 'http',
          scheme: 'bearer',
          bearerFormat: 'JWT',
        },
      },
    },
    paths: sortedPaths,
  };

  const outPath = path.join(ROOT, 'docs', 'openapi.json');
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, `${JSON.stringify(doc, null, 2)}\n`, 'utf8');
  console.log(
    `Generated docs/openapi.json (${Object.keys(sortedPaths).length} paths, ${operationCount} operations, v${version})`,
  );
}

main();
