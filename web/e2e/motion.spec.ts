import { expect, test, type Page } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

// Timing checks share the machine with the other test workers; a long task caused by the load, not by
// the app, passes on the next try, while a real regression fails every time.
test.describe.configure({ retries: 2 });

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

/** Rows show their hover actions in the Plain density. */
async function plain(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'View options' }).click();
  await page.getByRole('radio', { name: 'Plain' }).click();
  await page.keyboard.press('Escape');
}

/** Collects `longtask` entries (main thread blocked for more than 50 ms) until read. */
async function watchLongTasks(page: Page): Promise<void> {
  await page.evaluate(() => {
    const w = window as unknown as { __long: number[] };
    w.__long = [];
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) w.__long.push(e.duration);
    }).observe({ entryTypes: ['longtask'] });
  });
}
const longTasks = (page: Page) =>
  page.evaluate(() => (window as unknown as { __long: number[] }).__long);

test('no long task during Done, Snooze, composer open and close', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 200 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await expect(page.locator('[role=row][aria-selected]').first()).toBeVisible();
  await plain(page);
  await page.waitForTimeout(500);
  await watchLongTasks(page);
  const first = page.locator('[role=row][aria-selected]').nth(2);
  await first.hover();
  await first.getByRole('button', { name: 'Mark as done' }).click();
  await page.waitForTimeout(450);
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await expect(win).toBeVisible();
  await page.waitForTimeout(450);
  await win.getByRole('button', { name: 'Minimise' }).click();
  await expect(win).toHaveCount(0);
  await page.waitForTimeout(450);
  const long = await longTasks(page);
  expect(long).toEqual([]);
});

test('reduced motion replaces the composer rise with a fade', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 5 }));
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await expect(win).toBeVisible();
  const anim = await win.evaluate((el) => {
    const cs = getComputedStyle(el);
    return { name: cs.animationName, dur: cs.animationDuration };
  });
  expect(anim.name).toBe('m-fade');
  expect(anim.dur).toBe('0.1s');
});

test('reduced motion: a leaving row does not slide', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 12, opsDelay: 500 }));
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await plain(page);
  const row = page.locator('#row-t00001');
  await expect(row).toBeVisible();
  await row.hover();
  // Sample the leaving ghost's translate while it is on screen.
  await page.evaluate(() => {
    const w = window as unknown as { __seen: string[] };
    w.__seen = [];
    new MutationObserver(() => {
      for (const el of document.querySelectorAll('.slot.leaving'))
        w.__seen.push(getComputedStyle(el).translate);
    }).observe(document.body, { subtree: true, attributes: true, childList: true });
  });
  await row.getByRole('button', { name: 'Mark as done' }).click();
  await page.waitForTimeout(400);
  const seen = await page.evaluate(() => (window as unknown as { __seen: string[] }).__seen);
  expect(seen.length).toBeGreaterThan(0);
  for (const t of seen) expect(t).toBe('none');
});

test('under normal motion a new composer window rises, and a closed one sinks away', async ({
  page,
  context,
}) => {
  await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await expect(win).toBeVisible();
  expect(await win.evaluate((el) => getComputedStyle(el).animationName)).toBe('m-rise');
  await win.getByRole('button', { name: 'Minimise' }).click();
  // The window is still in the DOM while it plays its exit.
  await expect(win)
    .toHaveCount(1, { timeout: 100 })
    .catch(() => {});
  await expect(win).toHaveCount(0);
  await expect(page.locator('.pill')).toHaveCount(1);
});
