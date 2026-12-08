import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

/** Saves a screenshot when MAEL_SHOTS names a folder (for design review; CI leaves it unset). */
async function shot(page: import('@playwright/test').Page, name: string): Promise<void> {
  // Read through globalThis: the e2e files are type-checked without Node's types.
  const dir = (globalThis as { process?: { env: Record<string, string | undefined> } }).process?.env
    .MAEL_SHOTS;
  if (dir) await page.screenshot({ path: `${dir}/${name}.png` });
}

const rowOf = (page: import('@playwright/test').Page, text: string) =>
  page.locator('[role=row][aria-selected]', { hasText: text }).first();

test('Done moves the conversation out at once, Undo brings it back in the same place', async ({
  page,
  context,
}) => {
  // The server takes half a second, so anything instant on screen is optimistic.
  const server = await installMock(context, new MockServer({ threads: 12, opsDelay: 500 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.getByRole('button', { name: 'View options' }).click();
  await page.getByRole('radio', { name: 'Plain' }).click();
  await page.keyboard.press('Escape');
  const rowById = () => page.locator('#row-t00001');
  const target = rowById();
  const before = (await target.boundingBox())!.y;
  const above = await page
    .locator('[role=row][aria-selected]')
    .evaluateAll((els) => els.map((e) => e.textContent!.slice(0, 20)));
  await target.hover();
  // Time from the click to the row starting to leave.
  const ms = await page.evaluate(async () => {
    const row = [...document.querySelectorAll('[role=row][aria-selected]')].find((e) =>
      e.textContent!.includes('Re: Quarterly planning'),
    )!;
    const btn = row.querySelector('button[aria-label="Mark as done"]') as HTMLButtonElement;
    const t0 = performance.now();
    const seen = new Promise<number>((resolve) => {
      const mo = new MutationObserver(() => {
        if (row.classList.contains('leaving') || !document.contains(row)) {
          mo.disconnect();
          resolve(performance.now() - t0);
        }
      });
      mo.observe(row, { attributes: true });
      mo.observe(document.body, { childList: true, subtree: true });
    });
    btn.click();
    return seen;
  });
  expect(ms).toBeLessThan(50);
  await expect(page.getByRole('status').filter({ hasText: 'Marked as done' })).toBeVisible();
  await expect(rowById()).toHaveCount(0);
  await page.screenshot({ path: 'test-results/done-toast.png' });
  // Undo within the 500 ms the server is still thinking: the op is withdrawn or reversed, never lost.
  await page.getByRole('button', { name: /^Undo/ }).click();
  const back = rowById();
  await expect(back).toBeVisible();
  expect((await back.boundingBox())!.y).toBe(before);
  const after = await page
    .locator('[role=row][aria-selected]')
    .evaluateAll((els) => els.map((e) => e.textContent!.slice(0, 20)));
  expect(after).toEqual(above);
  // Whatever happened on the wire, the server's final state has the thread in the inbox again.
  await expect
    .poll(() => server.threads.get('t00001')!.labels.some((l) => l.startsWith('inbox')), {
      timeout: 5000,
    })
    .toBe(true);
});

test('Done view lists done conversations and Not done returns them', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 6 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.getByRole('button', { name: 'View options' }).click();
  await page.getByRole('radio', { name: 'Plain' }).click();
  await page.keyboard.press('Escape');
  await rowOf(page, 'Payment received').hover();
  await rowOf(page, 'Payment received').getByRole('button', { name: 'Mark as done' }).click();
  await expect.poll(() => server.opsReceived.some((o) => o.op === 'archive')).toBe(true);
  await page.getByRole('button', { name: 'Done', exact: true }).first().click();
  const done = rowOf(page, 'Payment received');
  await expect(done).toBeVisible();
  await done.hover();
  await done.getByRole('button', { name: 'Not done' }).click();
  await expect(rowOf(page, 'Payment received')).toHaveCount(0);
  await expect.poll(() => server.opsReceived.some((o) => o.op === 'undone')).toBe(true);
});

test('pinning moves the row up into the Pinned group', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 14 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const row = rowOf(page, 'Photos from the weekend');
  const y0 = (await row.boundingBox())!.y;
  await row.hover();
  await row.getByRole('button', { name: 'Pin' }).click();
  await expect
    .poll(async () => (await rowOf(page, 'Photos from the weekend').boundingBox())!.y)
    .toBeLessThan(y0);
});

test('actions work offline, survive a reload and sync when the network returns', async ({
  page,
  context,
}) => {
  const server = await installMock(context, new MockServer({ threads: 8 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.getByRole('button', { name: 'View options' }).click();
  await page.getByRole('radio', { name: 'Plain' }).click();
  await page.keyboard.press('Escape');
  await expect(rowOf(page, 'Lunch on Thursday?')).toBeVisible();
  server.offline = true;
  await rowOf(page, 'Payment received').hover();
  await rowOf(page, 'Payment received').getByRole('button', { name: 'Mark as done' }).click();
  await expect(rowOf(page, 'Payment received')).toHaveCount(0);
  expect(server.opsReceived).toHaveLength(0);
  // Reload with the API unreachable: the cache and the queued op come back from IndexedDB.
  await page.reload();
  await expect(rowOf(page, 'Lunch on Thursday?')).toBeVisible();
  await expect(rowOf(page, 'Payment received')).toHaveCount(0);
  server.offline = false;
  await expect
    .poll(() => server.opsReceived.some((o) => o.op === 'archive'), { timeout: 15_000 })
    .toBe(true);
  await expect(rowOf(page, 'Payment received')).toHaveCount(0);
});

test('two tabs stay in sync through the server', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 8 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.getByRole('button', { name: 'View options' }).click();
  await page.getByRole('radio', { name: 'Plain' }).click();
  await page.keyboard.press('Escape');
  const other = await context.newPage();
  await other.setViewportSize({ width: 1280, height: 800 });
  await other.goto('/mail/all_inboxes');
  await expect(rowOf(other, 'Payment received')).toBeVisible();
  await rowOf(page, 'Payment received').hover();
  await rowOf(page, 'Payment received').getByRole('button', { name: 'Mark as done' }).click();
  await expect(rowOf(other, 'Payment received')).toHaveCount(0, { timeout: 5000 });
});

test('a rejected action reverts and says why', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 8 }));
  server.failOps.add('archive');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.getByRole('button', { name: 'View options' }).click();
  await page.getByRole('radio', { name: 'Plain' }).click();
  await page.keyboard.press('Escape');
  await rowOf(page, 'Payment received').hover();
  await rowOf(page, 'Payment received').getByRole('button', { name: 'Mark as done' }).click();
  await expect(page.getByText(/Couldn't mark as done: rejected by the mock/)).toBeVisible();
  await expect(rowOf(page, 'Payment received')).toBeVisible();
});

test('a shortcut acts on the row under the pointer, not the last one opened', async ({
  page,
  context,
}) => {
  const server = await installMock(context, new MockServer({ threads: 12 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const first = page.locator('[data-thread-id]').nth(0);
  const third = page.locator('[data-thread-id]').nth(2);
  await first.click();
  await page.goBack();
  const id = await third.getAttribute('data-thread-id');
  await third.hover();
  await page.keyboard.press('e');
  await expect.poll(() => JSON.stringify(server.opsReceived)).toContain(id!);
});

test('Move to applies the chosen folder: no script error, the conversation leaves the inbox', async ({
  page,
  context,
}) => {
  await installMock(context, new MockServer({ threads: 6 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/mail/all_inboxes');
  const first = page.locator('[data-thread-id]').first();
  const id = await first.getAttribute('data-thread-id');
  await first.hover();
  await page.keyboard.press('v');
  await page.getByRole('dialog', { name: 'Move to' }).waitFor();
  await page
    .getByRole('option', { name: /Archive/ })
    .first()
    .click();
  await expect(page.getByRole('dialog', { name: 'Move to' })).toBeHidden();
  await expect(page.locator(`[data-thread-id="${id}"]`)).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('buttons with a title get the app tooltip, with the key as a hint', async ({
  page,
  context,
}) => {
  await installMock(context, new MockServer({ threads: 6 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.locator('[data-thread-id]').first().click();
  const move = page.getByRole('button', { name: 'Move to folder' });
  await move.hover();
  const tip = page.getByRole('tooltip');
  await expect(tip).toContainText('Move to');
  await expect(tip.locator('kbd')).toHaveText('V');
  // The browser's own tooltip is gone.
  await expect(move).not.toHaveAttribute('title', /.+/);
  await page.mouse.move(5, 5);
  await expect(tip).toBeHidden();
});

test('tapping outside the Move to picker closes it without opening what is underneath', async ({
  page,
  context,
}) => {
  await installMock(context, new MockServer({ threads: 6 }));
  await page.setViewportSize({ width: 390, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.locator('[data-thread-id]').first().hover();
  await page.keyboard.press('v');
  await page.getByRole('dialog', { name: 'Move to' }).waitFor();
  await page.mouse.click(195, 760);
  await expect(page.getByRole('dialog', { name: 'Move to' })).toBeHidden();
  await expect(page).toHaveURL(/all_inboxes$/);
});

test('on touch, pressing and holding an icon shows its tooltip and does not trigger it', async ({
  page,
  context,
}) => {
  await installMock(context, new MockServer({ threads: 6 }));
  await page.setViewportSize({ width: 390, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.locator('[data-thread-id]').first().click();
  const move = page.getByRole('button', { name: 'Move to folder' });
  await move.waitFor();
  // The mouse stays where the row was clicked; keep it off the dock so only the touch shows a tip.
  await page.mouse.move(2, 2);
  await expect(page.getByRole('tooltip')).toBeHidden();
  const touch = (type: string) =>
    move.evaluate(
      (el, t) =>
        el.dispatchEvent(
          new PointerEvent(t, { pointerType: 'touch', bubbles: true, cancelable: true }),
        ),
      type,
    );
  await touch('pointerdown');
  await expect(page.getByRole('tooltip')).toContainText('Move to');
  await touch('pointerup');
  await move.evaluate((el) => (el as HTMLElement).click());
  await expect(page.getByRole('dialog', { name: 'Move to' })).toBeHidden();
});

test('a new label is created from the Label as picker and lands on the conversation', async ({
  page,
  context,
}) => {
  const server = await installMock(context, new MockServer({ threads: 6 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.locator('[data-thread-id]').first().hover();
  const tid = await page.locator('[data-thread-id]').first().getAttribute('data-thread-id');
  await page.keyboard.press('l');
  const picker = page.getByRole('dialog', { name: 'Label as' });
  await picker.waitFor();
  const filter = picker.getByRole('combobox', { name: 'Filter' });

  // A name that is already a folder is refused before anything is sent.
  await filter.fill('Spam');
  await picker.getByRole('button', { name: 'Create label “Spam”' }).click();
  await expect(picker.getByRole('alert')).toHaveText(
    'A label or folder named Spam already exists.',
  );
  await shot(page, 'web-taken');

  await filter.fill('Taxes 2026');
  await shot(page, 'web-offer');
  await filter.press('ArrowDown');
  await filter.press('Enter');
  // The picker stays open and the new label shows ticked at once.
  const row = picker.getByRole('option', { name: 'Taxes 2026' });
  await expect(row.locator('.tick svg')).toBeVisible();
  await expect(picker.getByRole('button', { name: /Create label/ })).toHaveCount(0);
  await shot(page, 'web-done');

  await expect.poll(() => server.opsReceived.map((o) => o.op)).toEqual(['create_label', 'label']);
  const created = server.mailboxes.find((m) => m.name === 'Taxes 2026')!;
  expect(created.role).toBe('custom');
  await expect.poll(() => server.threads.get(tid!)!.labels).toContain(created.id);
});
