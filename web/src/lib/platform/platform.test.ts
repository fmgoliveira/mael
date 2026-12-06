import { afterEach, describe, expect, it } from 'vitest';
import {
  checkServer,
  clientPlatform,
  forgetServer,
  isDesktop,
  needsServer,
  normalizeServerUrl,
  saveServer,
  serverBase,
} from './index';

afterEach(() => {
  delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  localStorage.clear();
});

describe('normalizeServerUrl', () => {
  it('adds https and keeps only the origin', () => {
    expect(normalizeServerUrl('mail.example.com')).toBe('https://mail.example.com');
    expect(normalizeServerUrl(' https://mail.example.com/app/ ')).toBe('https://mail.example.com');
    expect(normalizeServerUrl('http://192.168.1.5:8080/')).toBe('http://192.168.1.5:8080');
  });
  it('rejects things that are not servers', () => {
    expect(normalizeServerUrl('')).toBeNull();
    expect(normalizeServerUrl('ftp://x.example')).toBeNull();
    expect(normalizeServerUrl('javascript:alert(1)')).toBeNull();
  });
});

describe('desktop mode', () => {
  it('is relative and needs nothing in a browser', () => {
    expect(isDesktop()).toBe(false);
    expect(clientPlatform()).toBe('web');
    expect(serverBase()).toBe('');
    expect(needsServer()).toBe(false);
  });
  it('asks for a server until one is saved', () => {
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    expect(clientPlatform()).toBe('windows');
    expect(needsServer()).toBe(true);
    saveServer('https://mail.example.com');
    expect(serverBase()).toBe('https://mail.example.com');
    expect(needsServer()).toBe(false);
    forgetServer();
    expect(needsServer()).toBe(true);
  });
});

describe('checkServer', () => {
  const answer = (body: unknown, ok = true) =>
    (async () => ({ ok, json: async () => body })) as unknown as typeof fetch;
  it('accepts a Mael health response', async () => {
    expect(await checkServer('https://x', answer({ status: 'ok', version: '1' }))).toBe(true);
  });
  it('rejects other answers and network errors', async () => {
    expect(await checkServer('https://x', answer({}, true))).toBe(false);
    expect(await checkServer('https://x', answer({ status: 'ok' }, false))).toBe(false);
    const boom = (async () => {
      throw new TypeError('x');
    }) as unknown as typeof fetch;
    expect(await checkServer('https://x', boom)).toBe(false);
  });
});
