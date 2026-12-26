# Connect Outlook.com and Microsoft 365 (Azure setup)

Mael reads Outlook mail through the Microsoft Graph API, signed in with **your own** Azure app
registration. It works for personal Outlook.com / Hotmail / Live addresses and for work or school
(Microsoft 365) accounts, and takes about 10 minutes. App registrations are free; no Azure
subscription or credit card is needed.

> IMAP with a password no longer works for Outlook.com and Microsoft 365 (Microsoft turned off basic
> authentication), so OAuth is the only route.

You need the public HTTPS address of your Mael server (`MAEL_PUBLIC_URL`, for example
`https://mail.example.com`).

## 1. Register the app

1. Open <https://entra.microsoft.com/> (or <https://portal.azure.com/>) and sign in. A personal Microsoft
   account gets a free default directory the first time.
2. **Entra ID → App registrations → New registration**.
3. Fill in:
   - **Name**: `Mael`
   - **Supported account types**: **Accounts in any organizational directory and personal Microsoft
     accounts** (this is what lets both Outlook.com and work accounts sign in).
   - **Redirect URI**: platform **Web**, value

     ```
     https://YOUR-PUBLIC-URL/api/v1/oauth/microsoft/callback
     ```
4. **Register**. On the *Overview* page copy the **Application (client) ID**.

## 2. Create a client secret

**Certificates & secrets → Client secrets → New client secret** → description `Mael server`, expiry
**24 months** → **Add**. Copy the **Value** right away (it is shown once, not the *Secret ID*).

> Put a reminder in your calendar a month before it expires. When it does, create a new secret, update
> `MAEL_MS_CLIENT_SECRET` and restart; accounts keep working because their own tokens are unaffected.

## 3. Permissions

**API permissions → Add a permission → Microsoft Graph → Delegated permissions**, tick:

| Permission | Why |
|---|---|
| `Mail.ReadWrite` | read, move, label and archive mail |
| `Mail.Send` | send mail |
| `MailboxSettings.Read` | time zone and mailbox settings |
| `Contacts.Read` | contact suggestions |
| `Calendars.Read` | read-only agenda, invitation conflicts and free times (Mael never writes events) |
| `User.ReadBasic.All` | pictures of colleagues in your organisation |
| `User.Read` | your address and name |
| `offline_access` | stay signed in (refresh token) |

(`openid`, `email` and `profile` are requested automatically.) Click **Add permissions**. You do not need
admin consent for your own personal account. For a **work or school** account, an administrator may have
disabled user consent; in that case ask them to approve the app, or press **Grant admin consent** yourself
if you are the administrator.

> **Upgrading from a version without calendar?** Add `Calendars.Read` here, then in Mael open
> **Settings → Accounts** and press **Reconnect to enable calendar** on each Microsoft account. Mail keeps
> working until you do.

## 4. Give them to Mael

In `deploy/.env`:

```
MAEL_PUBLIC_URL=https://YOUR-PUBLIC-URL
MAEL_MS_CLIENT_ID=00000000-0000-0000-0000-000000000000
MAEL_MS_CLIENT_SECRET=the-secret-value
MAEL_MS_TENANT=common
```

`MAEL_MS_TENANT`: `common` (personal and work, default), `organizations` (work only), `consumers`
(personal only), or one tenant id. Restart the server, then **Settings → Accounts → Add Outlook**.

## If something goes wrong

| Symptom | Cause and fix |
|---|---|
| `AADSTS50011` redirect URI mismatch | The URI in step 1 differs from `MAEL_PUBLIC_URL` + `/api/v1/oauth/microsoft/callback`. |
| `AADSTS7000215` invalid client secret | You copied the *Secret ID* instead of the *Value*, or the secret expired. Create a new one. |
| `AADSTS700016` / "unauthorized_client" for personal accounts | *Supported account types* excludes personal accounts. Edit it under **Authentication**, or use the manifest key `signInAudience: AzureADandPersonalMicrosoftAccount`. |
| `AADSTS65001` / "need admin approval" | Work tenant blocks user consent. Ask the administrator (step 3). |
| Account shows **Reconnect** | Password changed, access revoked at <https://account.live.com/consent/Manage> (or *My Apps* for work accounts), or a conditional-access policy requires a new sign-in. Press **Reconnect**. |
