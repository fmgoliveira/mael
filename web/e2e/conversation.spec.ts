import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context, page }) => {
  await seedSession(context);
  await page.setViewportSize({ width: 1280, height: 800 });
});

const body = (html: string) => ({
  message_id: 'x',
  html,
  text: null,
  attachments: [],
  unsubscribe: null,
  invite: null,
});

test('Ctrl+F: search page from the list, find bar in a conversation; Ctrl+Shift+F searches', async ({
  page,
  context,
}) => {
  const server = new MockServer({
    threads: 4,
    bodies: { 'm-t00000': body('<p>The budget for Q3. Budget again, and budget once more.</p>') },
  });
  await installMock(context, server);
  await page.goto('/mail/all_inboxes');
  await page.locator('[data-thread-id]').first().waitFor();

  // From the list: the search page, cursor in the field.
  await page.keyboard.press('Control+f');
  await expect(page).toHaveURL(/\/mail\/search%3A$/);
  await expect(page.getByRole('searchbox', { name: 'Search mail' })).toBeFocused();

  // In a conversation: find in it, matches inside the message counted and stepped through.
  await page.goto('/mail/all_inboxes/t00000');
  await page.frameLocator('iframe[title="Message content"]').locator('p').waitFor();
  await page.keyboard.press('Control+f');
  const find = page.getByRole('textbox', { name: 'Find in conversation' });
  await expect(find).toBeFocused();
  await find.fill('budget');
  await expect(page.getByText('1 of 3')).toBeVisible();
  await find.press('Enter');
  await expect(page.getByText('2 of 3')).toBeVisible();
  await find.press('Shift+Enter');
  await find.press('Shift+Enter');
  await expect(page.getByText('3 of 3')).toBeVisible();
  await page.screenshot({ path: 'test-results/find-in-conversation.png' });
  await find.fill('nothing like this');
  await expect(page.getByText('No matches')).toBeVisible();

  // Esc closes the bar only; a second Esc leaves the conversation.
  await find.press('Escape');
  await expect(find).toBeHidden();
  await expect(page).toHaveURL(/all_inboxes\/t00000$/);

  // Ctrl+Shift+F from inside the conversation: the search page.
  await page.keyboard.press('Control+Shift+F');
  await expect(page).toHaveURL(/\/mail\/search%3A$/);
  await expect(page.getByRole('searchbox', { name: 'Search mail' })).toBeFocused();
});

test('Done, Delete and Mark unread inside a conversation return to the list; read/unread say so', async ({
  page,
  context,
}) => {
  await installMock(context, new MockServer({ threads: 6 }));
  const dock = page.getByRole('toolbar', { name: 'Conversation actions' });

  await page.goto('/mail/all_inboxes/t00001');
  await dock.getByRole('button', { name: 'Done' }).click();
  await expect(page).toHaveURL(/\/mail\/all_inboxes$/);
  await expect(page.getByRole('status').filter({ hasText: 'Marked as done' })).toBeVisible();

  await page.goto('/mail/all_inboxes/t00002');
  await dock.getByRole('button', { name: 'Delete' }).click();
  await expect(page).toHaveURL(/\/mail\/all_inboxes$/);

  await page.goto('/mail/all_inboxes/t00003');
  const toggle = dock.getByRole('button', { name: /Mark as (un)?read/ });
  await expect(dock.getByRole('button', { name: 'Mark as unread' })).toBeVisible();
  await toggle.click();
  await expect(page).toHaveURL(/\/mail\/all_inboxes$/);
  await expect(page.getByRole('status').filter({ hasText: 'Marked as unread' })).toBeVisible();
  await page.screenshot({ path: 'test-results/marked-unread-toast.png' });

  // Pin stays in the conversation.
  await page.goto('/mail/all_inboxes/t00004');
  await dock.getByRole('button', { name: 'Pin' }).click();
  await expect(page).toHaveURL(/all_inboxes\/t00004$/);
});

test('with the list beside the reader, Done opens the next conversation', async ({
  page,
  context,
}) => {
  await context.addInitScript(() => {
    const k = 'mael.settings';
    const s = JSON.parse(localStorage.getItem(k) ?? '{}');
    localStorage.setItem(k, JSON.stringify({ ...s, layout: 'split' }));
  });
  await installMock(context, new MockServer({ threads: 6 }));
  await page.goto('/mail/all_inboxes');
  const rows = page.locator('[data-thread-id]');
  await rows.first().waitFor();
  const ids = await rows.evaluateAll((els) => els.map((e) => e.getAttribute('data-thread-id')));
  await rows.first().click();
  await expect(page).toHaveURL(new RegExp(`/${ids[0]}$`));
  await page
    .getByRole('toolbar', { name: 'Conversation actions' })
    .getByRole('button', { name: 'Done' })
    .click();
  await expect(page).toHaveURL(new RegExp(`/${ids[1]}$`));
});
