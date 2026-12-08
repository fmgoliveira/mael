import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

const body = (html: string) => ({
  message_id: 'x',
  html,
  text: null,
  attachments: [],
  unsubscribe: null,
  invite: null,
});

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

test('mail cannot run script or reach out, even if the server missed it', async ({
  page,
  context,
}) => {
  const evil = `
    <p id="hello">Hello</p>
    <script>window.__pwned = 1; parent.__pwned = 1;</script>
    <img src="x" onerror="window.__pwned=1; parent.__pwned=1">
    <svg onload="parent.__pwned=1"></svg>
    <a href="javascript:parent.__pwned=1">click</a>
    <iframe src="https://evil.example/frame"></iframe>
    <meta http-equiv="refresh" content="0;url=https://evil.example/">
    <style>@import url(https://evil.example/x.css); body { background: url(https://evil.example/bg.png) }</style>
    <link rel="stylesheet" href="https://evil.example/y.css">
    <img src="https://evil.example/pixel.gif">
    <img data-mael-src="https://evil.example/pixel2.gif">`;
  const server = new MockServer({ threads: 3, bodies: { 'm-t00000': body(evil) } });
  await installMock(context, server);
  // Chromium may still report a request that its CSP cancels; what matters is that none gets an answer.
  const answered: string[] = [];
  const blocked: string[] = [];
  page.on('response', (r) => {
    if (r.url().includes('evil.example')) answered.push(r.url());
  });
  page.on('requestfailed', (r) => {
    if (r.url().includes('evil.example')) blocked.push(`${r.url()} ${r.failure()?.errorText}`);
  });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes/t00000');
  const frame = page.frameLocator('iframe[title="Message content"]');
  await expect(frame.locator('#hello')).toBeVisible();
  await page.waitForTimeout(500);
  expect(
    await page.evaluate(() => (window as unknown as { __pwned?: number }).__pwned),
  ).toBeUndefined();
  expect(answered).toEqual([]);
  for (const b of blocked) expect(b).toMatch(/csp|BLOCKED/i);
  const sandbox = await page.locator('iframe[title="Message content"]').getAttribute('sandbox');
  expect(sandbox).not.toContain('allow-scripts');
  expect(sandbox).not.toContain('allow-top-navigation');
});

test('remote images load only after the person allows them', async ({ page, context }) => {
  const html =
    '<p>Newsletter</p><img data-mael-src="/api/v1/img?u=abc&amp;sig=def" width="10" height="10">';
  await installMock(context, new MockServer({ threads: 3, bodies: { 'm-t00000': body(html) } }));
  const imageRequests: string[] = [];
  await page.route('**/api/v1/img?**', (route) => {
    imageRequests.push(route.request().url());
    return route.fulfill({ status: 204 });
  });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes/t00000');
  await expect(page.getByText('Images are hidden to protect your privacy.')).toBeVisible();
  await page.waitForTimeout(300);
  expect(imageRequests).toEqual([]);
  await page.getByRole('button', { name: 'Show images' }).click();
  await expect.poll(() => imageRequests.length).toBeGreaterThan(0);
  await expect(page.getByText('Images are hidden to protect your privacy.')).toBeHidden();
});

test('a long newsletter renders at full height without an inner scrollbar', async ({
  page,
  context,
}) => {
  const long = `<table width="600"><tr><td>${Array.from({ length: 60 }, (_, i) => `<p style="height:60px;margin:0">Section ${i}</p>`).join('')}</td></tr></table>`;
  await installMock(context, new MockServer({ threads: 3, bodies: { 'm-t00000': body(long) } }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes/t00000');
  const iframe = page.locator('iframe[title="Message content"]');
  await expect(
    page.frameLocator('iframe[title="Message content"]').getByText('Section 59'),
  ).toBeAttached();
  await expect.poll(async () => (await iframe.boundingBox())?.height ?? 0).toBeGreaterThan(3500);
  const inner = await iframe.evaluate((el: HTMLIFrameElement) => {
    const d = el.contentDocument!.documentElement;
    return d.scrollHeight - d.clientHeight;
  });
  expect(inner).toBeLessThanOrEqual(1);
  await page.screenshot({ path: 'test-results/thread-long.png' });
});

test('mail with its own dark rules but black text gets readable text in the dark theme', async ({
  page,
  context,
}) => {
  const html =
    '<p style="margin:0;color:#000">Olá, black text</p><style data-mael-dark>body{background:#111 !important}</style>';
  await installMock(context, new MockServer({ threads: 3, bodies: { 'm-t00000': body(html) } }));
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes/t00000');
  const frame = page.frameLocator('iframe[title="Message content"]');
  await expect(frame.getByText('Olá, black text')).toBeVisible();
  // Its own dark background is used and the forgotten black text is lightened (no white-card fallback needed).
  await expect
    .poll(async () =>
      page.locator('iframe[title="Message content"]').evaluate((el: HTMLIFrameElement) => {
        const d = el.contentDocument!;
        const m = getComputedStyle(d.querySelector('p')!).color.match(/\d+/g)!.map(Number);
        return [getComputedStyle(d.body).backgroundColor, (m[0]! + m[1]! + m[2]!) / 3 > 140];
      }),
    )
    .toEqual(['rgb(17, 17, 17)', true]);
});

test('opening an unread conversation marks it read after one second', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 3 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes/t00000');
  await expect
    .poll(() => server.opsReceived.some((o) => o.op === 'mark_read' && 'read' in o && o.read), {
      timeout: 4000,
    })
    .toBe(true);
});

test('shows the thread view with messages and the action dock at the bottom', async ({
  page,
  context,
}) => {
  await installMock(context, new MockServer({ threads: 8 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes/t00001');
  await expect(page.getByRole('heading', { name: 'Re: Quarterly planning' })).toBeVisible();
  const dock = page.getByRole('toolbar', { name: 'Conversation actions' });
  await expect(dock.getByRole('button', { name: 'Reply', exact: true })).toBeVisible();
  await expect(dock.getByRole('button', { name: 'Reply all' })).toBeVisible();
  await expect(dock.getByRole('button', { name: 'Forward' })).toBeVisible();
  await page.screenshot({ path: 'test-results/thread-view.png' });
});
