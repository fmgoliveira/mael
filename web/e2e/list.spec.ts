import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

test('Smart Inbox groups conversations and pins on top', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 14 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await expect(page.getByText('Pinned', { exact: true }).first()).toBeVisible();
  await expect(page.getByText('People', { exact: true }).first()).toBeVisible();
  // Notifications and Newsletters start stacked into one row each.
  await expect(page.getByRole('button', { name: /GitHub|Revolut/ }).first()).toBeVisible();
  await page.screenshot({ path: 'test-results/list-compact.png' });
});

test('density switch changes row height and persists', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 30 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const row = () => page.locator('[role=option]').first();
  await expect.poll(async () => (await row().boundingBox())?.height).toBe(32);
  await page.getByRole('button', { name: 'View options' }).click();
  await page.getByRole('radio', { name: 'Cozy' }).click();
  await expect.poll(async () => (await row().boundingBox())?.height).toBe(52);
  await page.screenshot({ path: 'test-results/list-cozy.png' });
  await page.getByRole('radio', { name: 'Comfortable' }).click();
  await expect.poll(async () => (await row().boundingBox())?.height).toBe(68);
  await page.screenshot({ path: 'test-results/list-comfortable.png' });
  await page.reload();
  await expect.poll(async () => (await row().boundingBox())?.height).toBe(68);
});

test('virtualized: 10k conversations keep the DOM small and scroll smoothly', async ({
  page,
  context,
}) => {
  await installMock(context, new MockServer({ threads: 10_000 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await expect(page.locator('[role=option]').first()).toBeVisible({ timeout: 20_000 });
  await page.getByRole('button', { name: 'View options' }).click();
  await page.getByRole('radio', { name: 'Plain' }).click();
  await page.keyboard.press('Escape');
  expect(await page.locator('[role=option]').count()).toBeLessThan(60);
  // Measure frame times while scrolling through the list.
  const stats = await page.evaluate(async () => {
    const el = document.querySelector('[role=listbox]') as HTMLElement;
    const deltas: number[] = [];
    let last = performance.now();
    let y = 0;
    await new Promise<void>((resolve) => {
      const step = (t: number) => {
        deltas.push(t - last);
        last = t;
        y += 220;
        el.scrollTop = y;
        if (y < 200_000) requestAnimationFrame(step);
        else resolve();
      };
      requestAnimationFrame(step);
    });
    deltas.sort((a, b) => a - b);
    return {
      frames: deltas.length,
      median: deltas[deltas.length >> 1]!,
      p95: deltas[Math.floor(deltas.length * 0.95)]!,
      max: deltas.at(-1)!,
    };
  });
  console.log('scroll perf (10k rows):', JSON.stringify(stats));
  expect(stats.p95).toBeLessThan(34);
  expect(await page.locator('[role=option]').count()).toBeLessThan(60);
});

test('moving a conversation to another category updates the group and teaches the sender', async ({
  page,
  context,
}) => {
  const server = await installMock(context, new MockServer({ threads: 20 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const row = page.locator('[role=option]', { hasText: 'Lunch on Thursday?' }).first();
  await row.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Newsletters' }).click();
  await expect
    .poll(() =>
      server.opsReceived.some(
        (o) => o.op === 'set_category' && 'apply_to_sender' in o && o.apply_to_sender,
      ),
    )
    .toBe(true);
});
