# Changelog

All notable changes to gdrv. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## 0.6.0

- `owned --profile <NAME>` lists every item the account owns, wherever it is, biggest first
  (`drive-owned-list/v1`). `ls` finds only what is under a folder. This finds what takes storage
  out of sight: files in a folder another account owns, files in no folder (an old Backup and Sync
  computer's folders among them) and the trash. Each item has its `place`, its `path`, its
  `quota_bytes` (kept revisions included), its `size` and its `md5`. `by_place` totals each place; `matching` and `truncated` say what `items` holds.
  `--limit N`, `--min-bytes B` and `--folders` choose the rows.
- Built on cli-common v0.62.0.

## 0.5.1

- Built on cli-common v0.60.0: `self-update` re-signs with the Apple Development identity when
  the keychain has one, else `pk-cli-codesign`, and keeps the code identifier `gdrv`. It used to
  put every update back on `pk-cli-codesign`, so each update raised the keychain dialog again.

## 0.5.0

- `cat --range RANGE` prints only some of a file's bytes, without downloading the rest: `START-END`
  (both included, from 0), `START-` or `-N`. Repeat it, or give one range a line with
  `--ranges-from FILE` (`-` is standard input). Up to 8 requests run at once. The bytes come out in
  the order given, with nothing between them.
- A part of a file is not checked by md5, since Drive's covers the whole file. New reasons:
  `range_beyond_end` (exit 2, nothing printed) and `file_changed` (exit 5: discard the output).
- With `--json`, `cat` takes one range of at most 16 MiB: `drive-file/v1` gets a `range` object and
  leaves `md5` out.
- `auth key --help`, SECURITY.md and the vault notes speak of a run without a terminal instead of
  whether anybody is at the screen.
- With `--json`, an argument error (an unknown flag or value, a missing argument) is one JSON error
  document on stdout, as every other error is. It was text on stderr alone. Still exit 2.
- `auth key` without `--wait` and without a terminal waits 60 seconds (`GDRV_KEYCHAIN_WAIT`) for its
  dialog, then exits 3, reason `key_not_read`. It waited for ever.
- The error of an unanswered keychain dialog says not to run the command again at once, since each
  run raises another dialog.
- Built on cli-common v0.58.0. Nothing gdrv stores changes, and there is no new login.

## 0.4.2

- **Fixed: a command could read and write another Google account's Drive than
  its profile's.** In 0.4.1 and earlier, a `login --account` that moved a
  profile to another account stored the new tokens and then failed to write
  `drive.json` (a full disk, a file that cannot be written) left the profile
  named for the first account and using the second one's Drive. A command that
  was running during a `login --account` went on in the new account's Drive.
  The tokens' entry in the vault now names its account, and a command whose
  tokens are another account's sends nothing: exit 3, reason
  `account_mismatch`. To check a profile signed in by an earlier version, run
  `gdrv status --profile <NAME>`, which asks Google whose tokens they are and
  warns when they are not the profile's account's.
- `logout --revoke` revokes the grant while the sign-in is still stored, and
  then deletes it. It deleted first, so a keychain that did not give the key
  left a live grant and no tokens to revoke it with. That now stops it with
  nothing changed. A revocation that fails is exit 1, as before.
- `login` and `client import` check that the result can be stored before the
  browser opens or the client is read.
- **`error.reason` of a key the keychain did not give is `key_not_read`.** It was
  `credential_unreadable` where nobody answered, and missing where the dialog was
  denied. `credential_unreadable` means a damaged entry.
- `status` fails with that error when the key was not given. It said that the
  sign-in had lapsed, exit 0, and advised a new one.
- Built on cli-common v0.56.0. 0.4.1 reads what this version stores.

## 0.4.1

- `auth key` on a lost or damaged key (exit 1, reason `vault_key_unusable`)
  names the commands to run in its remedy, as every other command does. 0.4.0
  gave general advice there. The document's other fields are unchanged.
- Built on cli-common v0.55.0. Nothing gdrv stores changes: it has no
  `profiles rename`, its entries keep their names, and 0.4.0 reads them.

## 0.4.0

Every command that touches an account now names its profile, and nothing picks
one silently. **Breaking** for a caller that relied on `GDRV_DRIVE_PROFILE`, or
that ran `auth key` without a profile.

- **Breaking: `GDRV_DRIVE_PROFILE` is no longer read.** `login`, `status`,
  `logout`, `about`, `client import`, `folder` and their `auth` spellings take
  `--profile <NAME>` only. With the variable set and no flag they are exit 2,
  naming the variable. File commands take the profile from their address, as
  before, and ignore it.
- **Breaking: `auth key` requires `--profile <NAME>`**, which must be
  configured: exit 2 otherwise, before the keychain is read. Its `auth-key/v1`
  document is unchanged, except that the remedy for a needed dialog names the
  full command.
- An address on a profile that is not configured, or with none, is exit 2
  listing the configured profiles. `rm` and `rmdir` check this before they ask
  for confirmation, so without `--force` an unknown profile is exit 2 where it
  was exit 6. The reason is still `no_credential`.
- `client import --from-cli <CLI> --cli-profile <NAME>` copies the OAuth client
  another family CLI's Drive profile holds. The profile is always named. macOS
  may ask once to let gdrv read that CLI's key; a run with no terminal waits
  for the answer as long as it waits for gdrv's own (`GDRV_KEYCHAIN_WAIT`).
- `login` on a profile with no client names the profiles it can copy one from,
  and at a terminal offers the client when there is only one. A sign-in to
  another account than the profile's names the command that moves the profile.
- A process that cannot reach the keychain at all (its login session ended, or
  `HOME` is not its user's) is exit 5, reason `keychain_unreachable`, and
  removes nothing. It was reported as a lost key.
- A key that is lost or damaged is still exit 1, code `keychain`, now with
  reason `vault_key_unusable`. A command that reads the sign-in names the
  commands to run in its remedy; `auth key` gives general advice.
- Two runs that change `drive.json` at once both land: it is changed under a
  lock, `~/.config/gdrv/drive.json.lock`. A run that waits 10 seconds for it is
  exit 5.
- `logout --forget` and `profiles remove` delete gdrv's key from the keychain
  once no profile has anything stored. It used to stay.
- `logout --revoke` deletes the sign-in here before it revokes the grant. If the
  revocation fails it is exit 1, and the error names the page to remove access
  on. It used to keep the sign-in.
- `login` stores nothing when another command removed the profile, or changed
  its record, while the browser was open.
- Profiles still cannot be renamed. The README has the steps to change a name.
- Built on cli-common v0.52.0.

**Upgrading.** No new login: the profiles, the vault entries and the keychain
item keep their names and are read as 0.3 wrote them. Pass `--profile <NAME>`
in every caller first; 0.3 accepts it everywhere too.

**Rolling back.** Build 0.3.1, which has no release, from commit `5ae6903`
with `make install`, or install 0.3.0, which has no `auth key`. Either reads
what 0.4.0 wrote, with no new login and nothing to restore. Do not change profiles with both versions at
once: 0.3 does not take the lock.

## 0.3.1

- `auth key [--no-dialog | --wait N]`: reads the vault's key from the
  keychain past every cache and says whether macOS had to ask (auth-key/v1).
  `--no-dialog` tells a scheduled job whether it can read the key with nobody
  at the screen, and exits 3 when a dialog would be needed. Any read that
  fails exits non-zero.
- serde_json 1.0.157 (RUSTSEC-2026-0649, -0650, -0659) and serde 1.0.230
  (1.0.229 was yanked).

## 0.3.0

- `cat --export FORMAT` and `cp --export FORMAT`: one of Google's own
  documents converted through Drive's `files.export`, as `txt`, `md`, `html`,
  `pdf`, `docx` (Docs), `xlsx`, `csv` (Sheets) or `pptx` (Slides). A download
  is written owner-only, with the format's extension when the destination is a
  directory, and a file already there with the same bytes is left alone. Drive
  keeps no md5 of an export, so it is not checked: `--json` says
  an `export` object (`format`, `mime_type`, `from`, `md5_checked: false`) in
  place of `md5`, and the human output says so on stderr. New reasons:
  `not_exportable` (a folder or a file with bytes), `export_format` (a format
  the document does not offer; the remedy lists those it does) and
  `export_too_large` (Drive's 10 MB export limit).
- `cat`, `cp` and `rm` take a file's own id (`gdrive:<profile>/<id>`), so one
  of two files that share a name can be read, downloaded or trashed.
- `stat --help` no longer says that an item shared with the account often has
  no parent: that has not been observed. `docs/drive.md` separates what Google
  documents, what a real account answered, and what has not been observed.
- Built on cli-common v0.43.0.

## 0.2.0

- `permissions list <address>` (`drive-permission-list/v1`): who may open an
  item. Each grant has its type, role, email or domain, and its source
  (`direct`, `inherited` from a named folder above, or `unknown`);
  `link_sharing` lists the grants to anyone or to a domain; `can_share` says
  whether this account may change them. Read only. An item Drive will not list
  grants for is exit 3, reason `permissions_hidden`.
- `stat <address>` (`drive-item/v1`): one item's id, parent, size, modified
  time, md5, and whether this account owns it, has shared it and may share it.
  An address may name any file or folder by its id alone.
- `ls` rows have `parent`, the id of the folder each item is in: an added
  field of `drive-entry-list/v1`, always present.
- `client import --from-profile <NAME>` copies another profile's OAuth client
  (from cli-common v0.37.6), so a second sign-in of a Cloud project needs no
  client JSON.
- Built on cli-common v0.38.1. Licensed under AGPL-3.0-only.

## 0.1.1

- `cp` copies a tree several files at a time: uploads 4 at a time, after
  making every missing folder once, and downloads 8. Each file is still
  checked by md5, and the counts are unchanged. The first failure stops the
  copy, and what was copied before it stays.
- `cp --transfers N` (1 to 8) lowers how many files are in flight at once,
  as rclone's flag does. Uploads never go past 4.
- Built on cli-common v0.37.4.

## 0.1.0

The first release.

- Sign-in through Drive's own API with the owner's Desktop OAuth client:
  `login`, `status`, `logout`, `client import`, `profiles`, `about`, `folder`,
  and the family's `auth` spelling. Full `drive` scope by default, one
  profile per Google account, no default profile.
- Addresses `gdrive:<profile>/<folder id>[/<path>]`, where `root` is My Drive.
- File commands: `ls [-R]`, `cat`, `cp` (files and trees, both ways, every
  md5 compared, unchanged files skipped), `mv`, `rm` (to the trash), `mkdir`,
  `md5sum`, `duplicates`, and `rmdir` (an empty folder to the trash).
  `--json` on every command.
- `ls` and `md5sum` list every item with its Drive id, including items that
  share a name, as rclone does. A path through a shared name is refused
  (reason `duplicate_name`), and a folder's id addresses it directly.
- With no terminal on stdin, a keychain read waits at most 60 seconds
  (`GDRV_KEYCHAIN_WAIT`) and then exits 3.
- Built on cli-common v0.37.3.
