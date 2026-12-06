#!/usr/bin/env node
/**
 * Unified monorepo SemVer manager (`check`, `current`, `bump`).
 *
 * Keeps `package.json`, `frontend/package.json`, `backend/Cargo.toml`, and
 * `backend/Cargo.lock` (`name = "payroll-system"`) synchronized to one version.
 */
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(fileURLToPath(new URL('.', import.meta.url)), '..');
const SEMVER_RE = /^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$/;

const FILES = {
  rootPkg: join(ROOT, 'package.json'),
  frontendPkg: join(ROOT, 'frontend', 'package.json'),
  cargoToml: join(ROOT, 'backend', 'Cargo.toml'),
  cargoLock: join(ROOT, 'backend', 'Cargo.lock'),
  cratesDir: join(ROOT, 'backend', 'crates'),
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

function findTomlSectionRange(raw, sectionHeader) {
  const escaped = sectionHeader.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const headerRe = new RegExp(`^\\[${escaped}\\]\\s*(?:#.*)?$`, 'm');
  const headerMatch = headerRe.exec(raw);
  if (!headerMatch) return null;
  const bodyStart = headerMatch.index + headerMatch[0].length;
  const rest = raw.slice(bodyStart);
  const nextSectionMatch = /\r?\n\[[^\]]+\]/.exec(rest);
  const bodyEnd = nextSectionMatch ? bodyStart + nextSectionMatch.index : raw.length;
  return { start: headerMatch.index, bodyStart, bodyEnd };
}

function readTomlSectionField(raw, sectionHeader, key) {
  const range = findTomlSectionRange(raw, sectionHeader);
  if (!range) return null;
  const body = raw.slice(range.bodyStart, range.bodyEnd);
  const escapedKey = key.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = body.match(new RegExp(`^${escapedKey}\\s*=\\s*"([^"]+)"`, 'm'));
  return match ? match[1] : null;
}

function replaceTomlSectionVersion(raw, sectionHeader, nextVersion) {
  const range = findTomlSectionRange(raw, sectionHeader);
  if (!range) return { updated: raw, replaced: false };
  const body = raw.slice(range.bodyStart, range.bodyEnd);
  let replaced = false;
  const nextBody = body.replace(/(^version\s*=\s*")([^"]+)(")/m, (_m, p1, _old, p3) => {
    replaced = true;
    return `${p1}${nextVersion}${p3}`;
  });
  return {
    updated: `${raw.slice(0, range.bodyStart)}${nextBody}${raw.slice(range.bodyEnd)}`,
    replaced,
  };
}

function readCargoTomlVersion(filePath) {
  const raw = readFileSync(filePath, 'utf8');
  const version = readTomlSectionField(raw, 'package', 'version');
  if (!version) {
    throw new Error(`Could not locate [package] version in ${filePath}`);
  }
  return { raw, version };
}

function readCargoWorkspaceVersion(filePath) {
  const raw = readFileSync(filePath, 'utf8');
  return readTomlSectionField(raw, 'workspace.package', 'version');
}

function readWorkspaceMemberCrates() {
  if (!existsSync(FILES.cratesDir)) return [];
  const members = [];
  for (const entry of readdirSync(FILES.cratesDir, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const manifestPath = join(FILES.cratesDir, entry.name, 'Cargo.toml');
    if (!existsSync(manifestPath)) continue;
    const raw = readFileSync(manifestPath, 'utf8');
    const name = readTomlSectionField(raw, 'package', 'name');
    const version = readTomlSectionField(raw, 'package', 'version');
    const pkgRange = findTomlSectionRange(raw, 'package');
    const pkgBody = pkgRange ? raw.slice(pkgRange.bodyStart, pkgRange.bodyEnd) : '';
    const inheritsWorkspace = /^version\.workspace\s*=\s*true\b/m.test(pkgBody);
    if (name) {
      members.push({
        name,
        dirName: entry.name,
        manifestPath,
        raw,
        version,
        inheritsWorkspace,
      });
    }
  }
  return members;
}

function readCargoLockVersion(filePath, pkgName = 'payroll-system') {
  const raw = readFileSync(filePath, 'utf8');
  const escaped = pkgName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = raw.match(
    new RegExp(`(\\[\\[package\\]\\]\\r?\\nname\\s*=\\s*"${escaped}"\\r?\\nversion\\s*=\\s*")([^"]+)(")`),
  );
  if (!match) {
    throw new Error(`Could not locate ${pkgName} package version in ${filePath}`);
  }
  return { raw, version: match[2] };
}

function readAllVersions() {
  const rootPkg = readJsonVersion(FILES.rootPkg);
  const frontendPkg = readJsonVersion(FILES.frontendPkg);
  const cargoToml = readCargoTomlVersion(FILES.cargoToml);
  const workspaceVersion = readCargoWorkspaceVersion(FILES.cargoToml);
  const cargoLock = readCargoLockVersion(FILES.cargoLock, 'payroll-system');
  const workspaceMembers = readWorkspaceMemberCrates();

  const entries = [
    { label: 'package.json', version: rootPkg.version },
    { label: 'frontend/package.json', version: frontendPkg.version },
    { label: 'backend/Cargo.toml', version: cargoToml.version },
    ...(workspaceVersion
      ? [{ label: 'backend/Cargo.toml [workspace.package]', version: workspaceVersion }]
      : []),
    { label: 'backend/Cargo.lock (payroll-system)', version: cargoLock.version },
  ];

  for (const member of workspaceMembers) {
    if (!member.inheritsWorkspace) {
      entries.push({
        label: `backend/crates/${member.dirName}/Cargo.toml`,
        version: member.version,
      });
    } else if (!workspaceVersion) {
      entries.push({
        label: `backend/crates/${member.dirName}/Cargo.toml`,
        version: null,
      });
    }
    const lockEntry = readCargoLockVersion(FILES.cargoLock, member.name);
    entries.push({
      label: `backend/Cargo.lock (${member.name})`,
      version: lockEntry.version,
    });
  }

  return {
    entries,
    rootPkg,
    frontendPkg,
    cargoToml,
    cargoLock,
    workspaceMembers,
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
  const pkgResult = replaceTomlSectionVersion(raw, 'package', nextVersion);
  if (!pkgResult.replaced) {
    throw new Error('Failed to update version in backend/Cargo.toml');
  }
  const wsResult = replaceTomlSectionVersion(pkgResult.updated, 'workspace.package', nextVersion);
  return wsResult.updated;
}

function replaceCargoLockVersion(raw, nextVersion, workspaceMembers = []) {
  const names = ['payroll-system', ...workspaceMembers.map((m) => m.name)];
  let updated = raw;
  for (const pkgName of names) {
    const escaped = pkgName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    let replaced = false;
    updated = updated.replace(
      new RegExp(`(\\[\\[package\\]\\]\\r?\\nname\\s*=\\s*"${escaped}"\\r?\\nversion\\s*=\\s*")([^"]+)(")`),
      (_m, p1, _old, p3) => {
        replaced = true;
        return `${p1}${nextVersion}${p3}`;
      },
    );
    if (!replaced) {
      throw new Error(`Failed to update ${pkgName} version in backend/Cargo.lock`);
    }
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
  const nextMemberManifests = state.workspaceMembers
    .filter((m) => !m.inheritsWorkspace)
    .map((m) => {
      const res = replaceTomlSectionVersion(m.raw, 'package', nextVersion);
      if (!res.replaced) {
        throw new Error(`Failed to update version in backend/crates/${m.dirName}/Cargo.toml`);
      }
      return {
        relPath: `backend/crates/${m.dirName}/Cargo.toml`,
        manifestPath: m.manifestPath,
        content: res.updated,
      };
    });
  const nextCargoLock = replaceCargoLockVersion(
    state.cargoLock.raw,
    nextVersion,
    state.workspaceMembers,
  );
  const nextChangelog = release
    ? promoteChangelog(readFileSync(FILES.changelog, 'utf8'), nextVersion)
    : null;

  if (dryRun) {
    console.log(`[dry-run] Would bump version: ${current} -> ${nextVersion}`);
    console.log('  - package.json');
    console.log('  - frontend/package.json');
    console.log('  - backend/Cargo.toml');
    for (const m of nextMemberManifests) {
      console.log(`  - ${m.relPath}`);
    }
    console.log('  - backend/Cargo.lock');
    if (release) {
      console.log('  - CHANGELOG.md (promote [Unreleased])');
    }
    return;
  }

  writeFileSync(FILES.rootPkg, nextRootPkg, 'utf8');
  writeFileSync(FILES.frontendPkg, nextFrontendPkg, 'utf8');
  writeFileSync(FILES.cargoToml, nextCargoToml, 'utf8');
  for (const m of nextMemberManifests) {
    writeFileSync(m.manifestPath, m.content, 'utf8');
  }
  writeFileSync(FILES.cargoLock, nextCargoLock, 'utf8');
  if (nextChangelog !== null) {
    writeFileSync(FILES.changelog, nextChangelog, 'utf8');
  }

  const memberPaths = nextMemberManifests.map((m) => ` ${m.relPath}`).join('');
  console.log(`Bumped version: ${current} -> ${nextVersion}`);
  console.log('Next steps:');
  console.log(`  git add package.json frontend/package.json backend/Cargo.toml${memberPaths} backend/Cargo.lock${release ? ' CHANGELOG.md' : ''}`);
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
