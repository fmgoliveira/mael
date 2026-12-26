import { expect, test } from '@playwright/test';
import type { CalendarEvent } from '../src/lib/proto/CalendarEvent';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context }) => {
  await seedSession(context);
});

const at = (h: number, m = 0) => {
  const d = new Date();
  d.setHours(h, m, 0, 0);
  return d.getTime();
};

function event(over: Partial<CalendarEvent>): CalendarEvent {
  return {
    id: 'e1',
    account_id: 'a1',
    calendar_id: 'a1:primary',
    calendar_name: 'Work',
    color: 2,
    title: 'Design review',
    start_ms: at(23, 0),
    end_ms: at(23, 30),
    tz: null,
    all_day: false,
    location: 'Room 4',
    response: 'accepted',
    busy: true,
    web_link: 'https://calendar.example/e1',
    attendee_count: 3,
    ...over,
  } as CalendarEvent;
}

test('the agenda panel shows the day, opens an event and hides again', async ({
  page,
  context,
}) => {
  const server = new MockServer({ threads: 6 });
  server.agenda = {
    events: [
      event({
        id: 'ad',
        title: 'Holiday',
        all_day: true,
        start_ms: at(0),
        end_ms: at(0) + 86_400_000,
      }),
      event({}),
    ],
    status: {
      accounts: [{ account_id: 'a1', state: 'enabled', synced_at: Date.now(), error: null }],
      any_enabled: true,
    },
  };
  await installMock(context, server);
  await page.setViewportSize({ width: 1400, height: 800 });
  await page.goto('/mail/all_inboxes');

  const panel = page.getByRole('complementary', { name: 'Agenda' });
  await expect(panel).toBeVisible();
  await expect(panel.getByText('Design review')).toBeVisible();
  await expect(panel.getByText('Holiday')).toBeVisible();

  await panel.getByRole('button', { name: /Design review/ }).click();
  const pop = page.getByRole('dialog', { name: 'Design review' });
  await expect(pop).toContainText('Room 4');
  await expect(pop.getByRole('button', { name: 'Open in Google Calendar' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(pop).toBeHidden();

  await panel.getByRole('button', { name: 'Hide agenda' }).click();
  await expect(panel).toBeHidden();
});

test('there is no agenda without a calendar', async ({ page, context }) => {
  await installMock(context, new MockServer({ threads: 4 }));
  await page.setViewportSize({ width: 1400, height: 800 });
  await page.goto('/mail/all_inboxes');
  await expect(page.getByRole('button', { name: /compose/i }).first()).toBeVisible();
  await expect(page.getByRole('complementary', { name: 'Agenda' })).toHaveCount(0);
});

test('insert availability puts the chosen times into the message', async ({ page, context }) => {
  const server = new MockServer({ threads: 4 });
  server.agenda.status = {
    accounts: [{ account_id: 'a1', state: 'enabled', synced_at: Date.now(), error: null }],
    any_enabled: true,
  };
  const s = Date.UTC(2027, 0, 12, 10, 0);
  server.free = {
    slots: [0, 1, 2].map((i) => ({
      start_ms: s + i * 3_600_000,
      end_ms: s + i * 3_600_000 + 1_800_000,
    })),
    time_zone: 'Europe/Lisbon',
    synced_at: Date.now(),
  };
  await installMock(context, server);
  await page.setViewportSize({ width: 1400, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await win.getByRole('textbox', { name: 'Message body' }).click();
  await win.getByRole('button', { name: 'Insert availability' }).click();

  const pop = win.getByRole('dialog', { name: 'Insert availability' });
  await expect(pop.getByRole('checkbox')).toHaveCount(3);
  await expect(pop.getByRole('checkbox').first()).toBeChecked();
  await pop.getByRole('button', { name: 'Length' }).click();
  await page.getByRole('option', { name: '45 min', exact: true }).click();
  await expect.poll(() => server.freeQueries.at(-1)).toContain('duration=45');

  await pop.getByRole('checkbox').nth(2).uncheck();
  await pop.getByRole('button', { name: /^Insert 2/ }).click();
  const body = win.getByRole('textbox', { name: 'Message body' });
  await expect(body).toContainText("I'm free at these times (Europe/Lisbon):");
  await expect(body.locator('li')).toHaveCount(2);
});

test('the availability popover fits a short window and keeps its buttons in view', async ({
  page,
  context,
}) => {
  const server = new MockServer({ threads: 4 });
  server.agenda.status = {
    accounts: [{ account_id: 'a1', state: 'enabled', synced_at: Date.now(), error: null }],
    any_enabled: true,
  };
  const s = Date.UTC(2027, 0, 12, 10, 0);
  server.free = {
    slots: Array.from({ length: 8 }, (_, i) => ({
      start_ms: s + i * 3_600_000,
      end_ms: s + i * 3_600_000 + 1_800_000,
    })),
    time_zone: 'Europe/Lisbon',
    synced_at: Date.now(),
  };
  await installMock(context, server);
  await page.setViewportSize({ width: 1000, height: 560 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await win.getByRole('textbox', { name: 'Message body' }).click();
  await win.getByRole('button', { name: 'Insert availability' }).click();
  const pop = win.getByRole('dialog', { name: 'Insert availability' });
  await expect(pop.getByRole('checkbox')).toHaveCount(8);
  const box = (await pop.boundingBox())!;
  expect(box.y).toBeGreaterThanOrEqual(0);
  expect(box.y + box.height).toBeLessThanOrEqual(560);
  await expect(pop.getByRole('button', { name: /^Insert/ })).toBeInViewport();
});

test('the button explains how to enable the calendar when there is none', async ({
  page,
  context,
}) => {
  await installMock(context, new MockServer({ threads: 4 }));
  await page.setViewportSize({ width: 1400, height: 800 });
  await page.goto('/mail/all_inboxes');
  await page
    .getByRole('button', { name: /compose/i })
    .first()
    .click();
  const win = page.getByRole('region', { name: 'Compose message' });
  await win.getByRole('button', { name: 'Insert availability' }).click();
  await expect(win.getByText('Your calendar is not connected yet.')).toBeVisible();
  await win.getByRole('button', { name: /Open Settings/ }).click();
  await expect(page).toHaveURL(/settings\/accounts/);
});
