# MailStore user guide

## What MailStore does

MailStore downloads a copy of your mail and keeps it in a folder that you choose. You can put that
folder on a drive you own, and read and search the mail there.

MailStore only reads from your mail server. It does not send mail. It never changes, moves or
deletes anything on the server, and it does not mark messages as read.

## Create an archive

An archive is the folder that holds your mail. To start, create an archive and choose where the
folder goes.

- Use an internal drive, an external disk or a USB stick.
- Choose a folder that does not already hold an archive. A folder used only for MailStore is easiest
  to back up.
- Do not put the archive on a network share or in a cloud folder such as OneDrive or Dropbox.
  MailStore cannot protect the archive from two writers there.
- Leave enough free space. Large attachments take most of it.

## Encryption, password and recovery code

When you create an archive, you choose between an encrypted and a plaintext archive. Encryption is
the default.

### Encrypted archive

Your messages, the search index, your account passwords and your sign-in tokens are encrypted. You
need the archive password to open it. Choose a long password that you do not use anywhere else.

Someone who has the drive can still see that it holds a MailStore archive, and roughly how many
messages it holds and how big they are.

### Plaintext archive

Nothing is encrypted. There is no password. Anyone who has the folder can read your mail, your
account passwords and your sign-in tokens, and could use them to get into your mailbox. If you lose
such a drive, change your passwords and remove MailStore's access at your provider.

### Recovery code

When you create an encrypted archive, MailStore shows a recovery code: eight groups of four
characters. **It is shown only once.**

- Write it down or print it now.
- Keep it apart from the drive. Anyone who has the drive and the code can open the archive.
- If you forget the password, the code opens the archive and lets you set a new password.
- The code stays the same when you change the password.

**If you lose both the password and the recovery code, your mail cannot be recovered.** No one can
reset them for you.

## Add an account

To archive a mailbox, add its account. MailStore already knows the server settings of these
providers.

| Provider                   | How you sign in                         | Help page                                                                                                                        |
| -------------------------- | --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| Gmail                      | In the browser, or with an app password | [Create an app password](https://myaccount.google.com/apppasswords)                                                              |
| Outlook.com, Hotmail, Live | In the browser                          | [Microsoft help](https://support.microsoft.com/en-us/outlook/pop-imap-and-smtp-settings-for-outlook-com)                         |
| Microsoft 365              | In the browser                          | [Microsoft help](https://learn.microsoft.com/en-us/exchange/clients-and-mobile-in-exchange-online/pop3-and-imap4/pop3-and-imap4) |
| Yahoo Mail                 | App password                            | [Yahoo account security](https://login.yahoo.com/account/security)                                                               |
| iCloud Mail                | App password                            | [Apple help](https://support.apple.com/en-us/102525)                                                                             |
| AOL Mail                   | App password                            | [AOL help](https://help.aol.com/articles/Create-and-manage-app-password)                                                         |
| Fastmail                   | App password                            | [Fastmail help](https://www.fastmail.help/hc/en-us/articles/1500000278342-Server-names-and-ports)                                |
| Zoho Mail                  | Password or app password                | [Zoho help](https://www.zoho.com/mail/help/imap-access.html)                                                                     |
| GMX                        | Password                                | [GMX help](https://hilfe.gmx.net/pop-imap/imap/index.html)                                                                       |
| WEB.DE                     | Password                                | [WEB.DE help](https://hilfe.web.de/pop-imap/imap/imap-serverdaten.html)                                                          |
| Libero                     | Password                                | [Libero help](https://aiuto.libero.it/articolo/mail/configurare-libero-mail-con-client-di-posta-imap-e-smtp/)                    |
| Virgilio                   | Password                                | [Virgilio help](https://aiuto.virgilio.it/articolo/mail/configurare-virgilio-mail-con-client-di-posta-imap-e-smtp/)              |
| Tiscali                    | Password                                | [Tiscali help](https://assistenza.tiscali.it/)                                                                                   |
| Alice / TIM                | Password                                | [TIM help](https://www.tim.it/assistenza/assistenza-tecnica/mail/configurazione/protocolli-posta)                                |
| Aruba                      | Password                                | [Aruba help](https://guide.aruba.it/hosting-e-domini/email/configurazione-posta/parametri-configurazione-posta)                  |

For any other IMAP server, you enter the server name, the port (often 993), the connection type (TLS
or STARTTLS), your user name and your password. The server needs a valid security certificate.
Unencrypted connections are not possible.

### Sign in with the browser

MailStore opens your normal web browser. Sign in there with the same address as the account, and
allow the access. You do not type that password into MailStore. Sometimes a provider ends this
access, and you have to sign in again.

If MailStore says that browser sign-in is not available, use an app password for Gmail. Outlook.com
and Microsoft 365 work only with browser sign-in.

### App passwords

An app password is a separate password that your provider creates for one program. Use it instead of
your normal password.

For Gmail:

1. Turn on [2-Step Verification](https://myaccount.google.com/signinoptions/two-step-verification).
2. Create an [app password](https://myaccount.google.com/apppasswords).
3. Copy it at once, because Google does not show it again. Use it as the account password.

For the other providers, create the app password in the security settings of your account.

## Download your mail

To download mail, sync the account. MailStore downloads all the folders that the server offers, with
the attachments. New mail arrives in the archive only when you sync again.

- The first sync can take a long time. Later syncs download only what is new.
- You can cancel a sync. The mail already downloaded stays, and the next sync continues.
- If the connection drops, sync again.
- If some folders or messages fail, MailStore reports them and tries again at the next sync.

Sync only adds mail. A message that you delete on the server stays in your archive. A message that
you move to another folder on the server can then appear in both folders.

Before you delete mail on the server to free space, check that the sync ended without errors and
that you have a backup.

## Read your mail

Browse the accounts and their folders, and open a message to read it. You can give a folder a
different name in the archive. The name on the server does not change.

Images that a message would load from the internet are blocked. So tracking images cannot tell the
sender that you opened it.

You can save an attachment or open it with another program.

- A file that you save is a normal file. It is not protected by the archive password.
- In an encrypted archive, MailStore asks you to confirm before it opens an attachment with another
  program. It writes a readable temporary copy on the computer, and deletes it when you lock the
  archive or close MailStore. After a crash, the copy can stay there. It can also stay there if
  another program still has the file open when you lock the archive or close MailStore.

## Search

Search looks through the whole archive, in all accounts. It finds words in:

- the subject
- the sender's email address
- the message text
- the text of TXT, HTML, PDF and Word (DOCX) attachments

It does not search the sender's display name, the recipients or the date.

- A message must contain all the words that you type.
- The last word can be just the beginning: `inv` finds `invoice`.
- Capital letters and accents do not matter.
- `AND`, `OR`, `NOT` and quotation marks are not commands. Search cannot look for an exact phrase.

Not all attachment text is searchable. Pictures of scanned pages have no text to find. Very large,
damaged or slow files can be left out, and so can some files in a message with many attachments.

## Delete mail from the archive

You can delete one message, empty a folder, or delete a folder with its subfolders.

**There is no undo.** MailStore remembers what you deleted and does not download it again, even if
it is still on the server. The server is not touched.

- Deleting one message removes it from every folder of the archive.
- When you empty or delete a folder, a message that is also in another folder is kept.
- A deleted folder that still exists on the server comes back at the next sync. The messages you
  deleted do not.
- Older backups still contain the deleted mail.
- Deleting is not a secure wipe. A message file that another program holds open can stay on the
  drive. In a plaintext archive it can still be read.

If you remove an account, its saved password or sign-in and its folders are deleted, but its
messages stay in the archive. Messages that no other account holds then appear in no folder, and
you can find them only with search. Delete the messages first if you do not want to keep them.

## Lock the archive and remove the drive

Lock the archive when you leave the computer. It also locks when you close MailStore, and after 10
minutes without activity. Locking stops a running sync. A plaintext archive can be locked too, but
its files stay readable.

Lock the archive or close MailStore before you unplug the drive.

Only one computer, and one copy of MailStore, can use an archive at a time.

## Back up your archive

A drive can break or get lost. Keep a second copy on another drive.

1. Lock the archive or close MailStore.
2. Copy the whole archive folder, with everything in it.

To use the backup, open the copied folder as an archive, with the password or recovery code that was
valid when you made the copy. A copy made before a password change still opens with the old
password.

You can check the archive database for damage. This check does not read the message files, so it
does not prove that every message is intact.

## Common problems

**The password of an account is refused.** Check that you use an app password where the table asks
for one. If you changed the password at your provider, update it in the account. Your provider's
help page says whether IMAP access must be turned on.

**The archive is in use.** Close MailStore on the other computer. After a crash, wait two minutes.
MailStore can then offer to take over the archive. Accept only if you are sure that no other copy of
MailStore is using it. If the archive stays in use although MailStore is closed on every computer,
delete the file `.lock` in the archive folder. A computer with a wrong clock can cause this.

**An action is refused while a sync runs.** Wait for the sync to end, or cancel it.

**Search misses messages.** You can rebuild the search index. This can take a long time. Until it
ends, other actions wait and the archive cannot lock, so stay at the computer.

**The archive takes too much space.** Deleting mail removes the message files. Compacting the
archive then shrinks its database.

**The archive is from a newer version.** Update MailStore.

## Glossary

- **Archive:** the folder where MailStore keeps your mail.
- **IMAP:** the standard way for a program to read mail that is on a server.
- **Sign-in token:** the permission that MailStore keeps after browser sign-in.
- **Sync:** download the new mail of an account into the archive.
