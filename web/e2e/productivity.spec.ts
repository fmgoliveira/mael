import { expect, test, type Page } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

async function newMessage(page: Page, subject: string) {
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await expect(win).toBeVisible();
  const to = win.getByRole('combobox', { name: 'To' });
  await to.fill('ex');
  await to.press('ArrowDown');
  await to.press('Enter');
  await win.getByLabel('Subject').fill(subject);
  return win;
}

test('S snoozes the conversation and it waits in Snoozed', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 12 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.getByRole('button', { name: 'View options' }).click();
  await page.getByRole('radio', { name: 'Plain' }).click();
  await page.keyboard.press('Escape');
  const row = page.locator('#row-t00001');
  await row.hover();
  await page.keyboard.press('s');
  const dialog = page.getByRole('dialog', { name: 'Snooze until' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: /Tomorrow morning/ }).click();
  await expect(dialog).toBeHidden();
  await expect(page.locator('#row-t00001')).toHaveCount(0);
  await expect(page.getByText(/^Snoozed until Tomorrow/)).toBeVisible();

  await expect.poll(() => server.opsReceived.some((o) => o.op === 'snooze')).toBe(true);
  const op = server.opsReceived.find((o) => o.op === 'snooze')!;
  if (op.op === 'snooze') {
    const at = new Date(op.until);
    expect(at.getHours()).toBe(8);
    expect(at.getTime()).toBeGreaterThan(Date.now());
  }

  await page.getByRole('button', { name: 'Snoozed', exact: true }).click();
  await expect(page.locator('#row-t00001')).toBeVisible();
  await expect(page.locator('#row-t00001').getByText(/^Until Tomorrow/)).toBeVisible();
});

test('Undo on the snooze toast brings the conversation back', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 12 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.getByRole('button', { name: 'View options' }).click();
  await page.getByRole('radio', { name: 'Plain' }).click();
  await page.keyboard.press('Escape');
  await page.locator('#row-t00002').hover();
  await page.keyboard.press('s');
  await page
    .getByRole('dialog', { name: 'Snooze until' })
    .getByRole('button', { name: /Tomorrow morning/ })
    .click();
  await expect(page.locator('#row-t00002')).toHaveCount(0);
  await page.keyboard.press('z');
  await expect(page.locator('#row-t00002')).toBeVisible();
  // Withdrawn before it left, or reversed after: either way the thread ends up unsnoozed.
  await expect
    .poll(() => {
      const ops = server.opsReceived.map((o) => o.op);
      return !ops.includes('snooze') || ops.includes('unsnooze');
    })
    .toBe(true);
});

test('a custom snooze time is picked on a themed calendar, never in the past', async ({
  page,
  context,
}) => {
  const server = await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.locator('[data-thread-id]').first().hover();
  await page.keyboard.press('s');
  const dialog = page.getByRole('dialog', { name: 'Snooze until' });
  await dialog.getByRole('button', { name: /Pick date and time/ }).click();
  // Not the browser's own control, and days before today cannot be chosen.
  await expect(dialog.locator('input[type=datetime-local]')).toHaveCount(0);
  await expect(dialog.getByRole('button', { name: 'Previous month' })).toBeDisabled();
  await dialog.getByRole('button', { name: 'Next month' }).click();
  await dialog.locator('.day:not(.other):not(:disabled)').nth(14).click();
  await dialog.getByRole('button', { name: 'Hour' }).click();
  await page.getByRole('option', { name: '09', exact: true }).click();
  await dialog.getByRole('button', { name: 'Snooze', exact: true }).click();
  await expect.poll(() => server.opsReceived.some((o) => o.op === 'snooze')).toBe(true);
  const op = server.opsReceived.find((o) => o.op === 'snooze')!;
  if (op.op === 'snooze') {
    const at = new Date(op.until);
    expect(at.getHours()).toBe(9);
    expect(at.getDate()).toBe(15);
    expect(at.getTime()).toBeGreaterThan(Date.now());
  }
});

test('Send later schedules the message and lists it under Scheduled', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 8 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const win = await newMessage(page, 'See you later');
  await win.getByRole('button', { name: 'Schedule or add a reminder' }).click();
  const menu = win.getByRole('dialog', { name: 'Send options' });
  await menu.getByRole('button', { name: /Tomorrow morning/ }).click();
  await expect(win).toBeHidden();
  await expect(page.getByText(/^Scheduled for Tomorrow/)).toBeVisible();

  await expect.poll(() => server.opsReceived.some((o) => o.op === 'send')).toBe(true);
  const send = server.opsReceived.find((o) => o.op === 'send')!;
  if (send.op === 'send') {
    expect(new Date(send.send_at!).getHours()).toBe(8);
    expect(send.remind_after_days).toBeNull();
  }
  await page.getByRole('button', { name: /^Scheduled/ }).click();
  const list = page.getByRole('list', { name: 'Scheduled messages' });
  await expect(list.getByText('See you later')).toBeVisible();
  await expect(list.getByText(/^Sends Tomorrow/)).toBeVisible();
});

test('Ctrl+Shift+Enter opens the send menu, and a reminder goes with the message', async ({
  page,
  context,
}) => {
  const server = await installMock(context, new MockServer({ threads: 8 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const win = await newMessage(page, 'Reminder please');
  await win.getByLabel('Subject').press('Control+Shift+Enter');
  const menu = win.getByRole('dialog', { name: 'Send options' });
  await expect(menu).toBeVisible();
  await menu.getByRole('button', { name: 'Remind me if nobody answers' }).click();
  await page.getByRole('option', { name: 'In 3 days' }).click();
  await win.getByRole('button', { name: /^Send/ }).first().click();
  await expect.poll(() => server.opsReceived.some((o) => o.op === 'send')).toBe(true);
  const send = server.opsReceived.find((o) => o.op === 'send')!;
  if (send.op === 'send') {
    expect(send.remind_after_days).toBe(3);
    expect(send.send_at).toBeNull();
  }
});

test('Undo after Send takes the message back into an open draft', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 8 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const win = await newMessage(page, 'Oops wrong person');
  await win.getByRole('button', { name: /^Send/ }).first().click();
  await expect(win).toBeHidden();
  const toast = page.getByRole('status').filter({ hasText: 'Message sent' });
  await expect(toast).toBeVisible();
  await toast.getByRole('button', { name: /Undo/ }).click();
  await expect(
    page.getByRole('region', { name: 'Compose message' }).getByLabel('Subject'),
  ).toHaveValue('Oops wrong person');
  await expect.poll(() => server.opsReceived.some((o) => o.op === 'cancel_send')).toBe(true);
});

test('Undo send can be turned off in the settings', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/settings/productivity');
  await page.getByRole('button', { name: 'Undo send window' }).click();
  await page.getByRole('option', { name: 'Off' }).click();
  await expect
    .poll(() => server.opsReceived.find((o) => o.op === 'set_setting'))
    .toMatchObject({ op: 'set_setting', key: 'undo_seconds', value: 0 });
  await page.goto('/mail/all_inboxes');
  const win = await newMessage(page, 'No take backs');
  await win.getByRole('button', { name: /^Send/ }).first().click();
  const toast = page.getByRole('status').filter({ hasText: 'Message sent' });
  await expect(toast).toBeVisible();
  await expect(toast.getByRole('button', { name: /Undo/ })).toHaveCount(0);
});

test('Gatekeeper switch is saved per account and shows New senders', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/settings/productivity');
  await page.getByLabel('Personal').check();
  await expect
    .poll(() => server.opsReceived.find((o) => o.op === 'set_setting'))
    .toMatchObject({ key: 'gatekeeper.a1', value: true });
  await page.goto('/mail/all_inboxes');
  await expect(page.getByRole('button', { name: 'New senders' })).toBeVisible();
});

test('New senders can be allowed from the context menu', async ({ page, context }) => {
  const server = await installMock(
    context,
    new MockServer({
      threads: 3,
      extra: [
        {
          id: 'held1',
          account_id: 'a1',
          subject: 'Hello stranger',
          participants: [{ name: 'Nova', email: 'nova@new.example' }],
          snippet: 'hi',
          last_date: Date.now(),
          unread: true,
          pinned: false,
          category: 'people',
          labels: ['inbox-a1'],
          has_attachments: false,
          message_count: 1,
          sort_date: Date.now(),
          snoozed_until: null,
          reminder_at: null,
          wake_reason: null,
          screened: true,
          muted: false,
        },
      ],
    }),
  );
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/new_senders');
  const row = page.locator('[data-thread-id="held1"]');
  await expect(row).toBeVisible();
  // Held mail is not in the inbox.
  await row.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Allow sender' }).click();
  await expect
    .poll(() => server.opsReceived.find((o) => o.op === 'allow_sender'))
    .toMatchObject({ email: 'nova@new.example' });
});

test('rules: create, try, reorder and delete', async ({ page, context }) => {
  const server = await installMock(context, new MockServer({ threads: 5 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/settings/rules');
  await expect(page.getByText('No rules yet.')).toBeVisible();

  const make = async (name: string, from: string) => {
    await page.getByRole('button', { name: 'New rule' }).click();
    await page.getByLabel('Name').fill(name);
    await page.getByLabel('Condition 1 text').fill(from);
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByRole('list', { name: 'Rules' }).getByText(name)).toBeVisible();
  };
  await make('Shop mail', 'shop.example');
  await make('Bank mail', 'bank.example');
  expect(server.rules.map((r) => r.name)).toEqual(['Shop mail', 'Bank mail']);
  await expect(page.getByText('If from “shop.example”: mark read')).toBeVisible();

  await page.getByRole('button', { name: 'Move Bank mail up' }).click();
  await expect.poll(() => server.rules.map((r) => r.name)).toEqual(['Bank mail', 'Shop mail']);

  // Trying a draft rule asks the server how many recent conversations match.
  await page.getByRole('button', { name: 'New rule' }).click();
  await page.getByLabel('Name').fill('Draft');
  await expect(page.getByRole('button', { name: 'Save' })).toBeDisabled();
  await page.getByLabel('Condition 1 text').fill('x');
  await page.getByRole('button', { name: 'Try it' }).click();
  await expect(page.getByText('3 of your 200 newest inbox conversations match.')).toBeVisible();
  await page.getByRole('button', { name: 'Cancel' }).click();

  await page.getByRole('checkbox', { name: 'Rule Shop mail is on' }).uncheck();
  await expect.poll(() => server.rules.find((r) => r.name === 'Shop mail')?.enabled).toBe(false);

  await page
    .getByRole('listitem')
    .filter({ hasText: 'Bank mail' })
    .getByRole('button', { name: 'Delete' })
    .click();
  await expect.poll(() => server.rules.length).toBe(1);
});

test('a mailing list offers Unsubscribe, with and without marking its mail done', async ({
  page,
  context,
}) => {
  const server = await installMock(
    context,
    new MockServer({
      threads: 12,
      bodies: {
        'm-t00005': {
          message_id: 'm-t00005',
          html: '<p>Weekly news</p>',
          text: 'Weekly news',
          attachments: [],
          unsubscribe: { method: 'one_click', url: null },
          invite: null,
        },
      },
    }),
  );
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes/t00005');
  const banner = page.getByRole('status').filter({ hasText: 'This is a mailing list.' });
  await expect(banner).toBeVisible();
  await banner.getByRole('button', { name: 'Unsubscribe and mark done' }).click();
  await expect
    .poll(() => server.opsReceived.find((o) => o.op === 'unsubscribe'))
    .toMatchObject({ thread_id: 't00005', mark_done: true });
});

test('on a phone the snooze dialog and its choices are finger-sized', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 6 }));
  await context.addInitScript(() => {
    // The app asks for a coarse pointer to size touch targets.
  });
  await page.setViewportSize({ width: 390, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page.locator('[data-thread-id]').first().hover();
  await page.keyboard.press('s');
  const dialog = page.getByRole('dialog', { name: 'Snooze until' });
  await expect(dialog).toBeVisible();
  // The panel pops in: measure once it has settled.
  await page.waitForTimeout(400);
  const box = (await dialog.boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(390);
  for (const b of await dialog.getByRole('button').all()) {
    expect((await b.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  }
});
