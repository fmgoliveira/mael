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

test('Tab goes from the subject straight to the body; Alt+F10 reaches the toolbar', async ({
  page,
  context,
}) => {
  await installMock(context, new MockServer({ threads: 4 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  const body = win.getByRole('textbox', { name: 'Message body' });
  await expect(body).toBeVisible();
  const subject = win.getByLabel('Subject');
  await subject.fill('Hi');
  await subject.press('Tab');
  await expect(body).toBeFocused();

  await body.press('Alt+F10');
  await expect(win.getByRole('button', { name: 'Undo' })).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(win.getByRole('button', { name: 'Redo' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(body).toBeFocused();
  await expect(win).toBeVisible();
});

test('the chosen signature shows under the body', async ({ page, context }) => {
  const server = new MockServer({ threads: 4 });
  server.signatures = [{ id: 's1', name: 'Personal', html: '<p>Francisco<br>Mael</p>' }];
  await installMock(context, server);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await expect(win.getByRole('textbox', { name: 'Message body' })).toBeVisible();
  await expect(win.getByTitle('Signature', { exact: true })).toHaveCount(0);
  await win.getByRole('button', { name: 'Signature' }).click();
  await page
    .getByRole('listbox', { name: 'Signature' })
    .getByRole('option', { name: 'Personal' })
    .click();
  const sig = win.frameLocator('iframe[title="Signature"]');
  await expect(sig.getByText('Francisco')).toBeVisible();
  // Clicking it moves it into the text, where it can be edited for this message.
  const body = win.getByRole('textbox', { name: 'Message body' });
  await win.getByRole('button', { name: 'Edit', exact: true }).click();
  await expect(win.locator('iframe[title="Signature"]')).toHaveCount(0);
  await expect(body).toContainText('Francisco');
  await body.pressSequentially(' (on holiday)');
  await expect(body).toContainText('Mael (on holiday)');
  await expect(win.getByRole('button', { name: 'Signature' })).toHaveText(/No signature/);
});
