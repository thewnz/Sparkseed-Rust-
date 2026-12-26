// Runtime bridge and rollback switches for Rust core migration phases.
// Set SPARKSEED_RUST_CORE=0, SPARKSEED_RUST_SEARCH=0, or SPARKSEED_RUST_FIGURE=0
// to force pure-JS execution.

import { existsSync } from 'node:fs';
import { join } from 'node:path';

export function isRustCoreEnabled(env = process.env) {
  return env?.SPARKSEED_RUST_CORE !== '0';
}

export function isRustSearchEnabled(env = process.env) {
  return isRustCoreEnabled(env) && env?.SPARKSEED_RUST_SEARCH !== '0';
}

export function isRustFigureEnabled(env = process.env) {
  return isRustCoreEnabled(env) && env?.SPARKSEED_RUST_FIGURE !== '0';
}

export function locateRustCoreCli(env = process.env) {
  if (env?.SPARKSEED_RUST_CLI && existsSync(env.SPARKSEED_RUST_CLI)) {
    return env.SPARKSEED_RUST_CLI;
  }
  const exe = process.platform === 'win32' ? 'sparkseed-core-cli.exe' : 'sparkseed-core-cli';
  const candidates = [
    process.resourcesPath ? join(process.resourcesPath, exe) : '',
    env?.CARGO_TARGET_DIR ? join(env.CARGO_TARGET_DIR, 'release', exe) : '',
    env?.LOCALAPPDATA ? join(env.LOCALAPPDATA, 'sparkseed-rust-target', 'release', exe) : '',
    join(process.cwd(), 'target', 'release', exe),
  ].filter(Boolean);
  return candidates.find(p => existsSync(p)) || null;
}

export function getRustCoreStatus(env = process.env) {
  const enabled = isRustCoreEnabled(env);
  const cliPath = enabled ? locateRustCoreCli(env) : null;
  return {
    enabled,
    available: Boolean(cliPath),
    cliPath,
    mode: enabled && cliPath ? 'rust' : 'js-fallback',
  };
}

export function getRustSearchStatus(env = process.env) {
  const enabled = isRustSearchEnabled(env);
  const cliPath = enabled ? locateRustCoreCli(env) : null;
  return {
    enabled,
    available: Boolean(cliPath),
    cliPath,
    mode: enabled && cliPath ? 'rust' : 'js-fallback',
  };
}

export function getRustFigureStatus(env = process.env) {
  const enabled = isRustFigureEnabled(env);
  const cliPath = enabled ? locateRustCoreCli(env) : null;
  return {
    enabled,
    available: Boolean(cliPath),
    cliPath,
    mode: enabled && cliPath ? 'rust' : 'js-fallback',
  };
}
