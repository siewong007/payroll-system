#!/usr/bin/env node
/**
 * Unified monorepo SemVer manager (`check`, `current`, `bump`).
 *
 * Keeps `package.json`, `frontend/package.json`, `backend/Cargo.toml`, and
 * `backend/Cargo.lock` (`name = "payroll-system"`) synchronized to one version.
 */
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(fileURLToPath(new URL('.', import.meta.url)), '..');
const SEMVER_RE = /^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$/;

const FILES = {
  rootPkg: join(ROOT, 'package.json'),
  frontendPkg: join(ROOT, 'frontend', 'package.json'),
  cargoToml: join(ROOT, 'backend', 'Cargo.toml'),
  cargoLock: join(ROOT, 'backend', 'Cargo.lock'),
  changelog: join(ROOT, 'CHANGELOG.md'),
};

function isValidSemver(value) {
  return typeof value === 'string' && SEMVER_RE.test(value);
}

function readJsonVersion(filePath) {
  const raw = readFileSync(filePath, 'utf8');
  const data = JSON.parse(raw);
  return { raw, data, version: data.version ?? null };
}

function readCargoTomlVersion(filePath) {
  const raw = readFileSync(filePath, 'utf8');
  const match = raw.match(/(\[package\][\s\S]*?^version\s*=\s*")([^"]+)(")/m);
  if (!match) {
    throw new Error(`Could not locate [package] version in ${filePath}`);
  }
  return { raw, version: match[2] };
}

function readCargoLockVersion(filePath) {
  const raw = readFileSync(filePath, 'utf8');
  const match = raw.match(
    /(\[\[package\]\]\r?\nname\s*=\s*"payroll-system"\r?\nversion\s*=\s*")([^"]+)(")/,
  );
  if (!match) {
    throw new Error(`Could not locate payroll-system package version in ${filePath}`);
  }
  return { raw, version: match[2] };
}

function readAllVersions() {
  const rootPkg = readJsonVersion(FILES.rootPkg);
  const frontendPkg = readJsonVersion(FILES.frontendPkg);
  const cargoToml = readCargoTomlVersion(FILES.cargoToml);
  const cargoLock = readCargoLockVersion(FILES.cargoLock);

  return {
    entries: [
      { label: 'package.json', version: rootPkg.version },
      { label: 'frontend/package.json', version: frontendPkg.version },
      { label: 'backend/Cargo.toml', version: cargoToml.version },
      { label: 'backend/Cargo.lock', version: cargoLock.version },
    ],
    rootPkg,
    frontendPkg,
    cargoToml,
    cargoLock,
  };
}

function assertSynced(state) {
  const { entries } = state;
  const invalid = entries.filter((e) => !isValidSemver(e.version));
  const unique = new Set(entries.map((e) => e.version));

  if (invalid.length > 0 || unique.size !== 1) {
    console.error('Version mismatch or invalid SemVer detected across workspace manifests:');
    for (const entry of entries) {
      console.error(`  - ${entry.label}: ${entry.version ?? '(missing)'}`);
    }
    process.exit(1);
  }
  return entries[0].version;
}

function computeNextVersion(current, spec) {
  if (!spec) {
    throw new Error('Missing target version or bump kind (<patch|minor|major|x.y.z>).');
  }
  if (spec === 'patch' || spec === 'minor' || spec === 'major') {
    const match = current.match(SEMVER_RE);
    if (!match) {
      throw new Error(`Current version "${current}" is not valid SemVer.`);
    }
    let major = Number(match[1]);
    let minor = Number(match[2]);
    let patch = Number(match[3]);
    if (spec === 'major') {
      major += 1;
      minor = 0;
      patch = 0;
    } else if (spec === 'minor') {
      minor += 1;
      patch = 0;
    } else {
      patch += 1;
    }
    return `${major}.${minor}.${patch}`;
  }
  if (!isValidSemver(spec)) {
    throw new Error(`Invalid target SemVer "${spec}". Expected x.y.z or x.y.z-prerelease.`);
  }
  return spec;
}

function formatJsonWithVersion(raw, nextVersion) {
  const data = JSON.parse(raw);
  const ordered = {};
  if ('name' in data) {
    ordered.name = data.name;
  }
  for (const [key, value] of Object.entries(data)) {
    if (key === 'name' || key === 'version') continue;
    ordered[key] = value;
    if (key === 'private' && !('version' in ordered)) {
      ordered.version = nextVersion;
    }
  }
  if (!('version' in ordered)) {
    ordered.version = nextVersion;
  }
  // Preserve original key position if version was already present.
  if ('version' in data) {
    const preserved = {};
    for (const [key, value] of Object.entries(data)) {
      preserved[key] = key === 'version' ? nextVersion : value;
    }
    return `${JSON.stringify(preserved, null, 2)}\n`;
  }
  return `${JSON.stringify(ordered, null, 2)}\n`;
}

function replaceCargoTomlVersion(raw, nextVersion) {
  let replaced = false;
  const updated = raw.replace(
    /(\[package\][\s\S]*?^version\s*=\s*")([^"]+)(")/m,
    (_m, p1, _old, p3) => {
      replaced = true;
      return `${p1}${nextVersion}${p3}`;
    },
  );
  if (!replaced) {
    throw new Error('Failed to update version in backend/Cargo.toml');
  }
  return updated;
}

function replaceCargoLockVersion(raw, nextVersion) {
  let replaced = false;
  const updated = raw.replace(
    /(\[\[package\]\]\r?\nname\s*=\s*"payroll-system"\r?\nversion\s*=\s*")([^"]+)(")/,
    (_m, p1, _old, p3) => {
      replaced = true;
      return `${p1}${nextVersion}${p3}`;
    },
  );
  if (!replaced) {
    throw new Error('Failed to update payroll-system version in backend/Cargo.lock');
  }
  return updated;
}

function promoteChangelog(raw, nextVersion) {
  if (raw.includes(`## [${nextVersion}]`)) {
    throw new Error(`CHANGELOG.md already contains a section for [${nextVersion}].`);
  }
  const unreleasedHeader = '## [Unreleased]';
  const start = raw.indexOf(unreleasedHeader);
  if (start === -1) {
    throw new Error('CHANGELOG.md is missing "## [Unreleased]".');
  }
  const afterHeader = start + unreleasedHeader.length;
  const nextSectionRel = raw.slice(afterHeader).search(/\r?\n## \[/);
  const bodyEnd = nextSectionRel === -1 ? raw.length : afterHeader + nextSectionRel;
  const unreleasedBody = raw.slice(afterHeader, bodyEnd).trim();
  if (!unreleasedBody) {
    throw new Error('CHANGELOG.md "## [Unreleased]" section is empty; nothing to release.');
  }

  const today = new Date().toISOString().slice(0, 10);
  const replacement = `${unreleasedHeader}\n\n## [${nextVersion}] - ${today}\n\n${unreleasedBody}\n`;
  return `${raw.slice(0, start)}${replacement}${raw.slice(bodyEnd)}`;
}

function runCheck() {
  const state = readAllVersions();
  const version = assertSynced(state);
  console.log(`Version synced across all manifests: ${version}`);
}

function runCurrent() {
  const state = readAllVersions();
  const version = assertSynced(state);
  console.log(version);
}

function runBump(args) {
  let targetSpec = null;
  let release = false;
  let dryRun = false;

  for (const arg of args) {
    if (arg === '--release') {
      release = true;
    } else if (arg === '--dry-run') {
      dryRun = true;
    } else if (arg.startsWith('-')) {
      throw new Error(`Unknown flag: ${arg}`);
    } else if (!targetSpec) {
      targetSpec = arg;
    } else {
      throw new Error(`Unexpected extra argument: ${arg}`);
    }
  }

  const state = readAllVersions();
  const current = assertSynced(state);
  const nextVersion = computeNextVersion(current, targetSpec);

  const nextRootPkg = formatJsonWithVersion(state.rootPkg.raw, nextVersion);
  const nextFrontendPkg = formatJsonWithVersion(state.frontendPkg.raw, nextVersion);
  const nextCargoToml = replaceCargoTomlVersion(state.cargoToml.raw, nextVersion);
  const nextCargoLock = replaceCargoLockVersion(state.cargoLock.raw, nextVersion);
  const nextChangelog = release
    ? promoteChangelog(readFileSync(FILES.changelog, 'utf8'), nextVersion)
    : null;

  if (dryRun) {
    console.log(`[dry-run] Would bump version: ${current} -> ${nextVersion}`);
    console.log('  - package.json');
    console.log('  - frontend/package.json');
    console.log('  - backend/Cargo.toml');
    console.log('  - backend/Cargo.lock');
    if (release) {
      console.log('  - CHANGELOG.md (promote [Unreleased])');
    }
    return;
  }

  writeFileSync(FILES.rootPkg, nextRootPkg, 'utf8');
  writeFileSync(FILES.frontendPkg, nextFrontendPkg, 'utf8');
  writeFileSync(FILES.cargoToml, nextCargoToml, 'utf8');
  writeFileSync(FILES.cargoLock, nextCargoLock, 'utf8');
  if (nextChangelog !== null) {
    writeFileSync(FILES.changelog, nextChangelog, 'utf8');
  }

  console.log(`Bumped version: ${current} -> ${nextVersion}`);
  console.log('Next steps:');
  console.log(`  git add package.json frontend/package.json backend/Cargo.toml backend/Cargo.lock${release ? ' CHANGELOG.md' : ''}`);
  console.log(`  git commit -m "chore(release): v${nextVersion}"`);
  console.log(`  git tag -a v${nextVersion} -m "Release v${nextVersion}"`);
}

function main() {
  const [subcommand, ...rest] = process.argv.slice(2);
  if (subcommand === 'check') {
    runCheck();
  } else if (subcommand === 'current') {
    runCurrent();
  } else if (subcommand === 'bump') {
    runBump(rest);
  } else {
    console.error('Usage: node scripts/version.mjs <check|current|bump <patch|minor|major|x.y.z> [--release] [--dry-run]>');
    process.exit(1);
  }
}

try {
  main();
} catch (err) {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
}
