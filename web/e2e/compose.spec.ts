import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

test('compose, autocomplete a recipient, format and send', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 12 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await expect(win).toBeVisible();

  // Send stays disabled until there is a recipient.
  await expect(win.getByRole('button', { name: /^Send/ })).toBeDisabled();
  const to = win.getByRole('combobox', { name: 'To' });
  await to.fill('ex');
  await to.press('ArrowDown');
  await to.press('Enter');
  await expect(win.locator('.pill').first()).toBeVisible();
  await win.getByLabel('Subject').fill('Hello from tests');
  const body = win.getByRole('textbox', { name: 'Message body' });
  await body.click();
  await win.getByRole('button', { name: /^Bold/ }).click();
  await body.pressSequentially('Bold words');
  await expect(body.locator('strong')).toHaveText('Bold words');

  await win.getByRole('button', { name: /^Send/ }).click();
  await expect(win).toBeHidden();
  await expect(page.getByText('Message sent')).toBeVisible();
  await expect.poll(() => server.opsReceived.map((o) => o.op)).toContain('send');
  const saved = server.opsReceived.find((o) => o.op === 'save_draft');
  expect(saved).toBeTruthy();
  if (saved?.op === 'save_draft') {
    expect(saved.draft.subject).toBe('Hello from tests');
    expect(saved.draft.body_html).toContain('Bold words');
    expect(saved.draft.body_html).not.toContain('class=');
  }
});

test('Esc saves a draft; an empty window leaves no trace', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const compose = page.getByRole('button', { name: /compose/i }).first();
  await compose.click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await win.getByLabel('Subject').fill('Half-written');
  await page.keyboard.press('Escape');
  await expect(win).toBeHidden();
  await expect.poll(() => server.opsReceived.some((o) => o.op === 'save_draft')).toBe(true);

  const before = server.opsReceived.length;
  await compose.click();
  await expect(win).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(win).toBeHidden();
  expect(server.opsReceived.length).toBe(before);
});

test('reply fills recipients, subject and a collapsed quote', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.locator('[data-thread-id]').first().click();
  await page
    .getByRole('button', { name: /^Reply$/ })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await expect(win.getByLabel('Subject')).toHaveValue(/^Re: /);
  await expect(win.locator('.pill').first()).toBeVisible();
  await expect(win.getByRole('button', { name: 'Show quoted text' })).toBeVisible();
});
