import type { ConnectionSecurity } from '../proto/ConnectionSecurity';

export interface Preset {
  id: string;
  label: string;
  imapHost: string;
  imapPort: number;
  imapSecurity: ConnectionSecurity;
  smtpHost: string;
  smtpPort: number;
  smtpSecurity: ConnectionSecurity;
  /** Shown under the password field. */
  note: string;
}

/** Well-known IMAP providers. Gmail and Outlook use OAuth and arrive with M3. */
export const PRESETS: Preset[] = [
  {
    id: 'icloud',
    label: 'iCloud',
    imapHost: 'imap.mail.me.com',
    imapPort: 993,
    imapSecurity: 'tls',
    smtpHost: 'smtp.mail.me.com',
    smtpPort: 587,
    smtpSecurity: 'starttls',
    note: 'Use an app-specific password from appleid.apple.com. Your Apple ID password will not work.',
  },
  {
    id: 'fastmail',
    label: 'Fastmail',
    imapHost: 'imap.fastmail.com',
    imapPort: 993,
    imapSecurity: 'tls',
    smtpHost: 'smtp.fastmail.com',
    smtpPort: 465,
    smtpSecurity: 'tls',
    note: 'Create an app password in Fastmail under Settings, Privacy & Security, Integrations.',
  },
  {
    id: 'yahoo',
    label: 'Yahoo',
    imapHost: 'imap.mail.yahoo.com',
    imapPort: 993,
    imapSecurity: 'tls',
    smtpHost: 'smtp.mail.yahoo.com',
    smtpPort: 465,
    smtpSecurity: 'tls',
    note: 'Generate an app password in your Yahoo account security settings.',
  },
  {
    id: 'custom',
    label: 'Other',
    imapHost: '',
    imapPort: 993,
    imapSecurity: 'tls',
    smtpHost: '',
    smtpPort: 587,
    smtpSecurity: 'starttls',
    note: 'Use the password your provider gives you for mail apps.',
  },
];

/** Guesses the preset from the domain of an address (so typing the email picks the servers). */
export function presetForEmail(email: string): Preset | undefined {
  const d = email.split('@')[1]?.toLowerCase();
  if (!d) return undefined;
  if (d === 'icloud.com' || d === 'me.com' || d === 'mac.com') return PRESETS[0];
  if (d === 'fastmail.com' || d === 'fastmail.fm') return PRESETS[1];
  if (d.startsWith('yahoo.') || d === 'ymail.com') return PRESETS[2];
  return undefined;
}

/** Default port for a transport, used when the user switches security on the custom form. */
export function defaultPort(kind: 'imap' | 'smtp', sec: ConnectionSecurity): number {
  if (kind === 'imap') return sec === 'tls' ? 993 : 143;
  return sec === 'tls' ? 465 : sec === 'starttls' ? 587 : 25;
}

/** Plain-language text for each account status. `null` means nothing to say. */
export function statusText(status: string): { text: string; tone: 'ok' | 'busy' | 'bad' } {
  switch (status) {
    case 'ok':
      return { text: 'Connected', tone: 'ok' };
    case 'syncing':
      return { text: 'Connecting and syncing…', tone: 'busy' };
    case 'auth_error':
      return {
        text: 'The mail server rejected the username or password. Check them, or use an app password.',
        tone: 'bad',
      };
    default:
      return { text: 'Cannot reach the mail server. Mael keeps retrying.', tone: 'bad' };
  }
}
