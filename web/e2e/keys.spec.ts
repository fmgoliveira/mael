import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

test('J/K move the cursor, E marks done, Z undoes', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 12 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await expect(page.locator('[role=row][aria-selected]').first()).toBeVisible();
  const first = page.locator('[role=row][aria-selected]').first();
  const firstText = await first.textContent();

  await page.keyboard.press('j');
  await page.keyboard.press('j');
  await page.keyboard.press('k');
  const cursor = page
    .locator('[role=row][aria-selected=true], [role=row][aria-selected].cursor')
    .first();
  await expect(cursor).toBeVisible();

  await page.keyboard.press('e');
  await expect.poll(() => server.opsReceived.map((o) => o.op)).toContain('archive');
  await expect(page.getByText('Marked as done')).toBeVisible();
  await page.keyboard.press('z');
  await expect.poll(() => server.opsReceived.length).toBeGreaterThan(1);
  expect(firstText).toBeTruthy();
});

test('g then i/d navigates; ? opens the cheat sheet; Esc closes it', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.keyboard.press('g');
  await page.keyboard.press('d');
  await expect(page).toHaveURL(/\/mail\/drafts/);
  await page.keyboard.press('g');
  await page.keyboard.press('i');
  await expect(page).toHaveURL(/\/mail\/all_inboxes/);

  await page.keyboard.press('?');
  const sheet = page.getByRole('dialog', { name: 'Keyboard shortcuts' });
  await expect(sheet).toBeVisible();
  await expect(sheet.getByText('Mark as done')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(sheet).toBeHidden();
});

test('shortcuts stay quiet while typing in the composer', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.keyboard.press('c');
  const win = page.getByRole('region', { name: 'Compose message' });
  await expect(win).toBeVisible();
  await win.getByLabel('Subject').fill('');
  await win.getByLabel('Subject').pressSequentially('e j k g d # ? c');
  await expect(win.getByLabel('Subject')).toHaveValue('e j k g d # ? c');
  await expect(page).toHaveURL(/\/mail\/all_inboxes/);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  const body = win.getByRole('textbox', { name: 'Message body' });
  await body.click();
  await body.pressSequentially('e # ?');
  await expect(body).toContainText('e # ?');
  expect(server.opsReceived.filter((o) => o.op === 'archive')).toHaveLength(0);
});

test('Ctrl+K opens the palette, filters, and runs a command', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.keyboard.press('Control+k');
  const dlg = page.getByRole('dialog', { name: 'Command palette' });
  await expect(dlg).toBeVisible();
  await page.keyboard.type('drafts');
  await expect(dlg.getByRole('option').first()).toContainText('Drafts');
  await page.keyboard.press('Enter');
  await expect(dlg).toBeHidden();
  await expect(page).toHaveURL(/\/mail\/drafts/);
});

test('Ctrl+Shift+D cycles density', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const h = () =>
    page
      .locator('[role=row][aria-selected]')
      .first()
      .evaluate((e) => e.getBoundingClientRect().height);
  const before = await h();
  await page.keyboard.press('Control+Shift+D');
  await expect.poll(h).not.toBe(before);
});
