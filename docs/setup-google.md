# Connect Gmail (Google Cloud setup)

Mael signs in to Gmail through **your own** Google Cloud app, so no third party sees your mail. It is a
one-time setup of about 10 minutes. The app stays *unverified*, which is fine for personal use and only
shows a warning screen the first time you connect.

> **Why "In production"?** An app left in *Testing* makes Google expire every refresh token after
> 7 days, so Gmail would disconnect weekly. Publishing it to production (without Google's review) removes
> that limit. Unverified apps are capped at 100 users, far more than you need.

You need the public HTTPS address of your Mael server (`MAEL_PUBLIC_URL`, for example
`https://mail.example.com`). Google refuses plain `http://` redirect addresses except `localhost`.

## 1. Create the project

1. Open <https://console.cloud.google.com/> and sign in with the Google account that will own the app
   (any account works, it does not have to be the mailbox you connect).
2. Top bar → project picker → **New project** → name it `Mael` → **Create**, then select it.

## 2. Turn on the APIs

**APIs & Services → Library**, then search for and **Enable** both:

- **Gmail API**
- **People API** (used for contact suggestions)
- **Google Calendar API** (read-only agenda, invitation conflicts and free times)

## 3. Consent screen

**APIs & Services → OAuth consent screen** (newer consoles call it **Google Auth Platform**):

1. **Get started** / **Branding**: app name `Mael`, your email as support email, your email as developer
   contact.
2. **Audience**: choose **External**.
3. **Data access** (scopes) → **Add or remove scopes** → under *Manually add scopes* paste these and
   **Update**:

   ```
   openid
   email
   profile
   https://mail.google.com/
   https://www.googleapis.com/auth/contacts.readonly
   https://www.googleapis.com/auth/calendar.events.readonly
   https://www.googleapis.com/auth/calendar.calendarlist.readonly
   ```

   `https://mail.google.com/` is the full-mailbox scope that Mael needs to read, label, archive and send.
   Google marks it *restricted*; unverified personal apps may still use it. The two calendar scopes are
   read-only: Mael lists your calendars and reads events, and never creates, edits or deletes any.

   **Upgrading from a version without calendar?** Enable the Calendar API, add the two scopes here, then
   in Mael open **Settings → Accounts** and press **Reconnect to enable calendar** on each Google account
   (Google asks for the new permission once). Mail keeps working until you do.
4. **Audience** → under *Publishing status* click **Publish app** → **Confirm**. The status must read
   **In production**.

## 4. Create the OAuth client

**APIs & Services → Credentials → Create credentials → OAuth client ID**

- Application type: **Web application**, name `Mael server`.
- **Authorized redirect URIs** → **Add URI**:

  ```
  https://YOUR-PUBLIC-URL/api/v1/oauth/google/callback
  ```

  It must match `MAEL_PUBLIC_URL` exactly (scheme, host, no trailing slash before `/api`).
- **Create**, then copy the **Client ID** and **Client secret**.

## 5. Give them to Mael

In `deploy/.env` (see `deploy/.env.example`):

```
MAEL_PUBLIC_URL=https://YOUR-PUBLIC-URL
MAEL_GOOGLE_CLIENT_ID=123456789-abc.apps.googleusercontent.com
MAEL_GOOGLE_CLIENT_SECRET=GOCSPX-...
```

Restart the server (`docker compose up -d`). In Mael: **Settings → Accounts → Add Gmail**.

## 6. First sign-in

Google shows **"Google hasn't verified this app"**. That is expected: click **Advanced → Go to Mael
(unsafe)**, tick all requested permissions (especially *Read, compose, send, and permanently delete all
your email*), and **Continue**. You are sent back to Mael and the first sync starts.

## If something goes wrong

| Symptom | Cause and fix |
|---|---|
| `redirect_uri_mismatch` | The redirect URI in step 4 differs from `MAEL_PUBLIC_URL` + `/api/v1/oauth/google/callback`. Fix one of them. |
| `access_denied` or "app is being tested" | The app is still in *Testing*, or your address is missing from *Test users*. Publish it (step 3.4). |
| Gmail disconnects after a week | Same cause: the app is in *Testing*. |
| Account shows **Reconnect** | You revoked Mael at <https://myaccount.google.com/permissions>, changed your password, or the token was unused for 6 months. Press **Reconnect** and sign in again. |
| "Mael did not receive a refresh token" | You had connected before and Google skipped consent. Remove Mael at the permissions page above, then connect again. |

## Fallback: IMAP + app password (no Google Cloud app)

If you would rather not create a Google Cloud project, add the account as a normal IMAP account. You lose
Gmail labels, native threads and server-side search, but mail, folders, send and sync work.

1. Turn on **2-Step Verification** for the Google account.
2. Create an **app password** at <https://myaccount.google.com/apppasswords> (name it `Mael`).
3. In Mael: **Settings → Accounts → Add account → IMAP**:

   | | |
   |---|---|
   | IMAP | `imap.gmail.com`, port `993`, TLS |
   | SMTP | `smtp.gmail.com`, port `465`, TLS |
   | Username | your full Gmail address |
   | Password | the 16-character app password |

Google Workspace admins can disable app passwords; in that case use the OAuth route above.
