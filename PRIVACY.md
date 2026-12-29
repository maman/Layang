# Layang privacy policy

Last updated: 29 December 2026

Layang is a desktop email client for Gmail. It runs on your computer and keeps your mail there. Nobody who makes Layang can read your mail, your contacts or your account details.

## What Layang accesses

When you add a Google account, Layang asks Google for permission to:

- **Read, send and organise your mail** (`gmail.modify`). This lets Layang show your inbox, send messages, and apply labels, archive, snooze or move mail to Trash. It can't permanently delete mail.
- **Read your Gmail settings** (`gmail.settings.basic`), such as your send-as addresses and signatures.
- **Know your email address** (`openid`, `email`), so Layang can tell your accounts apart.
- **Use a private app folder in your Google Drive** (`drive.appdata`), only if you turn on Sync snoozes and settings. Layang can see only the files it created there, not the rest of your Drive.

## Where your data goes

- **Your mail stays on your computer.** Layang stores a copy of your mail, attachments and search index in its own folder (`~/.var/app/io.github.maman.Layang/`). Layang talks directly to Google's servers. No other server gets your mail.
- **Your sign-in stays in your system's password store**, such as KWallet or GNOME Keyring. Layang never writes it to a plain file.
- **Snoozes and settings, if you turn on sync,** go to the private app folder in your own Google Drive.
- **Instant notifications, if your version has them and you turn them on,** go through a small relay run by Layang's developer on Cloudflare Workers. When Gmail tells the relay that your inbox changed, the relay sends your computer an encrypted wake-up through your UnifiedPush service. Your computer then checks Gmail itself. The relay never receives your mail, your sign-in or Google's change details. It stores only a hashed form of your email address and your device's push registration. Registrations expire after 14 days without renewal. Its logs hold counts only and are deleted after at most 30 days. Google (Pub/Sub) and Cloudflare process this data for the relay.

Layang has no analytics, no advertising and no tracking. It blocks remote images in mail unless you allow them for a sender, so senders can't tell when you open their mail.

## Google API data

Layang's use and transfer of information received from Google APIs to any other app will adhere to the [Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy), including the Limited Use requirements. Layang uses Google data only to provide its email features to you. It doesn't sell it, doesn't use it for advertising, and doesn't let people read it.

## Removing your data

- Remove an account in Layang's settings to delete its local copy and sign-in.
- Uninstall Layang with `flatpak uninstall --delete-data io.github.maman.Layang` to delete everything it stored.
- Revoke Layang's access at any time at [myaccount.google.com/permissions](https://myaccount.google.com/permissions).

## Contact

Questions about this policy: open an issue at [github.com/maman/Layang](https://github.com/maman/Layang/issues).
