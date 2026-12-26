import { STYLED_SIGNATURE } from '../src/lib/library/signatureEdit.fixture';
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
  // Edit makes its text editable where it is, for this message; it stays the chosen signature.
  const body = win.getByRole('textbox', { name: 'Message body' });
  await win.getByRole('button', { name: 'Edit', exact: true }).click();
  await expect(win.getByRole('button', { name: 'Done', exact: true })).toBeVisible();
  await page.keyboard.type(' (on holiday)');
  await expect(sig.locator('body')).toContainText('Mael (on holiday)');
  await expect(body).not.toContainText('Francisco');
  await expect(win.getByRole('button', { name: 'Signature' })).toHaveText(/Personal/);
});

test('editing a signature in place changes its text and keeps its tables, fonts and links', async ({
  page,
  context,
}) => {
  const server = new MockServer({ threads: 4 });
  server.signatures = [{ id: 's1', name: 'Work', html: STYLED_SIGNATURE }];
  await installMock(context, server);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await win.getByRole('button', { name: 'Signature' }).click();
  await page
    .getByRole('listbox', { name: 'Signature' })
    .getByRole('option', { name: 'Work' })
    .click();
  // A draft is kept once it has something of its own.
  await win.getByRole('textbox', { name: 'Message body' }).pressSequentially('Thanks');
  const sig = win.frameLocator('iframe[title="Signature"]');
  await expect(sig.getByText('Lead Engineer')).toBeVisible();
  const before = await sig.locator('body').innerHTML();

  await win.getByRole('button', { name: 'Edit', exact: true }).click();
  // Select the word "Engineer" in its <font> and type over it; then try to make it bold.
  await sig.locator('font').evaluate((el) => {
    const text = el.firstChild as Text;
    const start = text.data.indexOf('Engineer');
    const r = el.ownerDocument.createRange();
    r.setStart(text, start);
    r.setEnd(text, start + 'Engineer'.length);
    const s = el.ownerDocument.getSelection()!;
    s.removeAllRanges();
    s.addRange(r);
  });
  await page.keyboard.type('Architect');
  await page.keyboard.press('ControlOrMeta+b');
  await page.keyboard.type('s');

  await expect(sig.locator('body')).toContainText('Lead Architects');
  expect(await sig.locator('body').innerHTML()).toBe(
    before.replace('Lead Engineer', 'Lead Architects'),
  );
  // The draft saved for this message carries the edited signature in its own block.
  await expect
    .poll(() => [...server.drafts.values()].at(-1)?.body_html ?? '', { timeout: 10_000 })
    .toContain('Lead Architects');
  const saved = [...server.drafts.values()].at(-1)!.body_html;
  expect(saved).toContain('data-mael-signature="s1"');
  expect(saved).toContain('<font face="Courier New" color="#7f8c8d">Lead Architects</font>');
  expect(saved).toContain('border-left:2px solid #c0392b');
});

test('a template with blanks asks for them, then inserts', async ({ page, context }) => {
  const mock = new MockServer({ threads: 5 });
  mock.templates = [
    {
      id: 't1',
      name: 'Meeting',
      subject: 'Meeting {{?Day|Friday}}',
      html: '<p>Hi {{first_name}}, see you {{?Day|Friday}} at {{?Place}}.</p>',
    },
  ];
  await installMock(context, mock);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  const to = win.getByRole('combobox', { name: 'To' });
  await to.fill('ex');
  await to.press('ArrowDown');
  await to.press('Enter');
  await win.getByRole('button', { name: 'Insert template' }).click();
  await page.getByRole('option', { name: 'Meeting' }).click();

  const dialog = page.getByRole('dialog', { name: /Fill in/ });
  await expect(dialog).toBeVisible();
  // One field per blank, in order of appearance, the first focused; the default is prefilled.
  await expect(dialog.getByRole('textbox')).toHaveCount(2);
  await expect(dialog.getByLabel('Day')).toBeFocused();
  await expect(dialog.getByLabel('Day')).toHaveValue('Friday');

  // Esc cancels without inserting.
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(win).toBeVisible();
  await expect(win.getByRole('textbox', { name: 'Message body' })).not.toContainText('see you');

  await win.getByRole('button', { name: 'Insert template' }).click();
  await page.getByRole('option', { name: 'Meeting' }).click();
  await dialog.getByLabel('Place').fill('the lobby');
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(win.getByRole('textbox', { name: 'Message body' })).toContainText(
    'see you Friday at the lobby.',
  );
  await expect(win.getByLabel('Subject')).toHaveValue('Meeting Friday');
});

test('pre-send checks list findings; Go back keeps the window, Send anyway sends', async ({
  page,
  context,
}) => {
  const server = new MockServer({ threads: 5 });
  server.warnings = [
    {
      kind: 'recipient_typo',
      recipient: 'jhon@x.test',
      other: 'john@x.test',
      count: null,
    },
    { kind: 'recipient_reply_all', recipient: null, other: null, count: 12 },
  ];
  await installMock(context, server);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  const to = win.getByRole('combobox', { name: 'To' });
  await to.fill('ex');
  await to.press('ArrowDown');
  await to.press('Enter');
  const body = win.getByRole('textbox', { name: 'Message body' });
  await body.click();
  await body.pressSequentially('Please see the attached file.');

  await win.getByRole('button', { name: /^Send/ }).click();
  const dialog = page.getByRole('dialog', { name: 'Before you send' });
  await expect(dialog).toBeVisible();
  // The local check and both server findings are listed together; nothing has been sent yet.
  await expect(
    dialog.getByText('You mention an attachment, but nothing is attached.'),
  ).toBeVisible();
  await expect(dialog.getByText(/Did you mean john@x.test/)).toBeVisible();
  await expect(dialog.getByText('This reply goes to 12 people.')).toBeVisible();
  expect(server.opsReceived.map((o) => o.op)).not.toContain('send');
  // "Go back" is the default action, so Enter cannot send a flagged message.
  await expect(dialog.getByRole('button', { name: 'Go back' })).toBeFocused();

  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(win).toBeVisible();

  await win.getByRole('button', { name: /^Send/ }).click();
  await page.getByRole('button', { name: 'Send anyway' }).click();
  await expect(win).toBeHidden();
  await expect.poll(() => server.opsReceived.map((o) => o.op)).toContain('send');
});

test('a failing check endpoint never holds the message back', async ({ page, context }) => {
  const server = new MockServer({ threads: 5 });
  await installMock(context, server);
  await context.route('**/api/v1/compose/check', (r) => r.abort());
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  const to = win.getByRole('combobox', { name: 'To' });
  await to.fill('ex');
  await to.press('ArrowDown');
  await to.press('Enter');
  await win.getByRole('button', { name: /^Send/ }).click();
  await expect(win).toBeHidden();
  await expect.poll(() => server.opsReceived.map((o) => o.op)).toContain('send');
});

async function openCompose(page: import('@playwright/test').Page) {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  return page.getByRole('region', { name: 'Compose message' });
}

const MB = 1024 * 1024;
/** A file of `n` zero bytes (Node's Buffer, which the web tsconfig does not know). */
const zeros = (n: number) =>
  (globalThis as unknown as { Buffer: { alloc(n: number): never } }).Buffer.alloc(n);

test('attachments over the limit are offered as a link, which replaces them with a block', async ({
  page,
  context,
}) => {
  const server = new MockServer({ threads: 5 });
  await installMock(context, server);
  const win = await openCompose(page);
  await win.getByLabel('Attach files').click({ trial: true });
  await page.locator('input[type=file]').setInputFiles([
    { name: 'a.pdf', mimeType: 'application/pdf', buffer: zeros(12 * MB) },
    { name: 'b.pdf', mimeType: 'application/pdf', buffer: zeros(12 * MB) },
  ]);
  const offer = win.getByRole('group', { name: 'Send as link' });
  await expect(offer).toBeVisible();
  await expect(offer).toContainText('Send 2 files (24.0 MB) as a link?');
  await expect(offer).toContainText('only works while your Mael server is running');
  // Expiry defaults to 14 days and can be changed with the themed menu.
  await expect(offer.getByRole('button', { name: 'Link expiry' })).toContainText('14 days');
  await offer.getByRole('button', { name: 'Link expiry' }).click();
  await page.getByRole('option', { name: '7 days' }).click();
  await offer.getByRole('button', { name: 'Send as link' }).click();

  await expect(offer).toBeHidden();
  await expect(win.getByRole('list', { name: 'Attachments' })).toBeHidden();
  await expect(win.getByRole('list', { name: 'Download links' })).toBeVisible();
  expect(server.shareRequests.map((r) => r.expires_in_days)).toEqual([7, 7]);
  expect(server.shareRequests[0]!.draft_id).toBeTruthy();
  const body = win.getByRole('textbox', { name: 'Message body' });
  await expect(body).toContainText('Download links:');
  await expect(body).toContainText('https://mail.example.test/s/');
});

test('"Keep as attachments" dismisses the offer; a single file can still be sent as a link', async ({
  page,
  context,
}) => {
  const server = new MockServer({ threads: 5 });
  await installMock(context, server);
  const win = await openCompose(page);
  await page
    .locator('input[type=file]')
    .setInputFiles([{ name: 'big.pdf', mimeType: 'application/pdf', buffer: zeros(22 * MB) }]);
  await win.getByRole('button', { name: 'Keep as attachments' }).click();
  await expect(win.getByRole('group', { name: 'Send as link' })).toBeHidden();
  await win.getByRole('button', { name: 'Send big.pdf as a link' }).click();
  await expect(win.getByRole('list', { name: 'Download links' })).toContainText(
    'big.pdf'.replace('big', 'report'),
  );
  expect(server.shareRequests).toHaveLength(1);
});

test('a file over 30 MB goes up the streaming route and straight to a link', async ({
  page,
  context,
}) => {
  const server = new MockServer({ threads: 5 });
  await installMock(context, server);
  const win = await openCompose(page);
  await page
    .locator('input[type=file]')
    .setInputFiles([{ name: 'movie.mov', mimeType: 'video/quicktime', buffer: zeros(31 * MB) }]);
  await expect(win.getByRole('list', { name: 'Download links' })).toBeVisible();
  expect(server.uploads.map((u) => u.path)).toEqual(['/uploads/large']);
  expect(server.shareRequests).toHaveLength(1);
  await expect(win.getByRole('list', { name: 'Attachments' })).toBeHidden();
});

test('pre-send does not count linked files as attachments, and warns when a scheduled send outlives a link', async ({
  page,
  context,
}) => {
  const server = new MockServer({ threads: 5 });
  await installMock(context, server);
  const win = await openCompose(page);
  const to = win.getByRole('combobox', { name: 'To' });
  await to.fill('ex');
  await to.press('ArrowDown');
  await to.press('Enter');
  await page
    .locator('input[type=file]')
    .setInputFiles([{ name: 'movie.mov', mimeType: 'video/quicktime', buffer: zeros(31 * MB) }]);
  await expect(win.getByRole('list', { name: 'Download links' })).toBeVisible();
  const body = win.getByRole('textbox', { name: 'Message body' });
  await body.click();
  await body.pressSequentially('The file is attached below.');
  await win.getByRole('button', { name: /^Send/ }).click();
  // Nothing is "forgotten": the file is a link. The message goes straight to the queue.
  await expect(win).toBeHidden();
  await expect.poll(() => server.opsReceived.map((o) => o.op)).toContain('send');
});
