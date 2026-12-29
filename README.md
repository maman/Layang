# Layang

Layang is a fast email client for Gmail on the KDE Plasma desktop. *Layang* is Javanese for "letter".

It talks to Gmail through Google's own Gmail API, the way Mimestream does on macOS, and follows KDE's Human Interface Guidelines so it looks and behaves like the rest of Plasma. It is distributed as a Flatpak.

> **Status:** early development. The design is done and the mail engine has a working prototype, but there is no app to install yet.

## What Layang does

- **Reads, sends and organises your Gmail.** A sidebar with your accounts, a combined inbox, Gmail's categories and labels; a list of conversations in the middle; the open conversation on the right.
- **Works with several Gmail accounts** side by side, with one combined inbox.
- **Feels instant.** Archive, label, snooze and send appear on screen immediately and work offline; Layang syncs with Gmail in the background.
- **Snooze, undo send and scheduled send.** Gmail's API has no scheduled send, so Layang sends scheduled mail itself. A scheduled message goes out only while Layang is running, you're online, and your keyring is unlocked; otherwise it goes out as soon as all three are true again. Snoozed mail comes back on the same conditions.
- **Fits into Plasma:** desktop notifications with Reply and Archive, an unread count on the taskbar, mail search from KRunner, and mail links that open in Layang.

## Why Layang asks for access to your Google account

Layang is a mail client, so it needs permission to read, send and organise your Gmail and to read your Gmail settings, such as your send-as addresses. It uses that access only to show and manage your mail on your own computer.

- Your mail is stored on your computer, not on any server run by Layang's developer.
- Your sign-in is kept in your system's password store, such as KWallet.
- Layang has no analytics, no advertising and no tracking.

If Layang says it couldn't open your keyring, unlock KWallet (or GNOME Keyring) and press Retry. If it says it needs a keyring app, install or turn on KWallet or GNOME Keyring, sign out of your desktop and back in, then press Retry. Your mail and sign-in are kept in the meantime.

The [privacy policy](PRIVACY.md) gives the details, including the optional features that use your Google Drive app folder and a push relay. The [terms of use](TERMS.md) cover the rest.

Layang is an independent project and is not affiliated with Google. Gmail is a trademark of Google LLC.

## License

Layang is free software, licensed under `GPL-2.0-only OR GPL-3.0-only`.
