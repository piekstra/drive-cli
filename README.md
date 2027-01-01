# gdrv

Google Drive from the command line, for scripts and agents. It goes through
Drive's own API with an OAuth client of your own, and every file it copies is
checked by md5.

**Unofficial; not affiliated with or endorsed by Google.**

```sh
gdrv login --profile home                      # once per Google account, in the browser
gdrv ls gdrive:home/root                       # My Drive's top level
gdrv cp ./reports gdrive:home/root/Reports     # a tree up; unchanged files are skipped
gdrv cp gdrive:home/1Synthetic_folder ./copy   # a folder's tree down
gdrv md5sum gdrive:home/1Synthetic_folder      # as md5sum prints
gdrv rm --force gdrive:home/root/Reports/old.txt   # to the trash
```

Every command takes `--json` and prints one document tagged
`"schema": "<name>/v1"`. It follows the piekstra CLI family's spec,
`piekstra-cli/1` ([DESIGN.md](https://github.com/piekstra/cli-common/blob/main/DESIGN.md)),
and is built on cli-common's `pk-cli-drive`.

## Install

```sh
git clone https://github.com/piekstra/drive-cli && cd drive-cli
make install           # cargo install --locked, then signs the binary on macOS
gdrv self-update       # later: the latest release from GitHub
```

Release assets for `aarch64-apple-darwin`, `x86_64-apple-darwin` and
`x86_64-unknown-linux-gnu` are on the
[releases page](https://github.com/piekstra/drive-cli/releases).

## Signing in

gdrv signs in with a Desktop app OAuth client from a Google Cloud project you
own. [pk-cli-drive's guide](https://github.com/piekstra/cli-common/blob/main/crates/pk-cli-drive/docs/google-drive.md#registering-the-oauth-client)
has the steps: enable the Drive API, set up the consent screen, make a Desktop
app client, and download its JSON.

```sh
gdrv login --profile home --client-file ~/Downloads/client_secret_….json
```

`login` stores the client, opens Google's consent page in the browser, and
waits for you to allow it. The client and the tokens are stored in gdrv's vault,
not in the file you downloaded, so delete that file afterwards. Pipe the JSON
in with `--client-stdin` to keep it off disk entirely.

| Command | What it does |
|---|---|
| `login --profile <NAME>` | Sign a profile in to one Google account. `--scope file` asks for `drive.file` instead of full Drive; `--account <EMAIL>` refuses a sign-in to any other account |
| `status --profile <NAME>` | Whether the profile is signed in, and as whom. `--local` reads no keychain |
| `logout --profile <NAME>` | Remove the profile's sign-in from this machine. `--revoke` revokes the grant at Google first: if that fails the sign-in is removed all the same and it is exit 1, and the error names the page to remove access on, since a second run has nothing left to revoke. `--forget` removes the profile too, and the key in the keychain once no profile is left |
| `client import --profile <NAME>` | Store a client for a profile without signing in: `--file`, `--stdin`, `--from-profile <NAME>` to copy another profile's, or `--from-cli <CLI> --cli-profile <NAME>` to copy one from another family CLI's Drive profile |
| `profiles list` | The profiles on this machine. Needs no profile and reads no keychain |
| `profiles remove <NAME>` | Remove a profile: its sign-in, its OAuth client and its record. Asks first, or needs `--force` |
| `about --profile <NAME>` | The account and its storage |
| `owned --profile <NAME> [--limit N] [--min-bytes B] [--folders]` | Every item the account owns, wherever it is, biggest first (`drive-owned-list/v1`). Each item has a `place`: `my_drive`, `other_folder` (a folder another account owns; the path starts at its id in brackets), `no_folder` (such as an old Backup and Sync computer's folders) or `trash`. `quota_bytes` is what Drive counts against the storage, kept revisions included; `by_place` totals every item whatever the flags leave out; `matching` counts the rows the flags choose, and `truncated` says `--limit` cut them. Use it when `about` reports more storage than `ls -R` finds. Needs the `drive` scope; with `drive.file` it lists only what gdrv made |
| `folder create <FOLDER> --profile <NAME>`, `folder list --profile <NAME>` | Folders at the top of My Drive |
| `auth login`, `auth status`, `auth logout` | The family's spelling of the same three, with the same `--profile <NAME>` |
| `auth key --profile <NAME> [--no-dialog \| --wait N]` | Read the vault's key from the keychain and say whether macOS had to ask (auth-key/v1). Run it first after an install; `--no-dialog` tells a scheduled job whether it can read the key without raising a dialog (exit 3 when a dialog would be needed); `--wait N` bounds how long it waits for a dialog's answer; without it, `GDRV_KEYCHAIN_WAIT` and its default apply. Exits non-zero whenever the key was not read |

### Profiles

A profile is one Google account. Every command that touches an account names
its profile, and nothing picks one for it: there is no default and no current
profile, no environment variable or setting names one, and a lone profile is
not picked either.

| Commands | How they name the profile |
|---|---|
| `status`, `logout`, `about`, `owned`, `folder`, `auth status`, `auth logout`, `auth key` | `--profile <NAME>` |
| `login`, `auth login`, `client import` | `--profile <NAME>`, which makes the profile if it is new |
| `profiles remove` | `<NAME>`, or `--profile <NAME>` |
| The [file commands](#file-commands) | The address, `gdrive:<profile>/...` |
| `profiles list`, `config`, `info`, `completions`, `self-update`, `--help`, `--version` | None: they touch no account |

A missing or unknown profile is exit 2, before any keychain read or request,
and the error lists the configured names.

A `login` or `client import` stores nothing when another command removed the
profile, or changed its record, while it waited for you.

`login` and `client import` add a profile, so there is no `profiles add`. A
profile cannot be renamed. To use another name, sign in under it and remove the
old one; addresses that name the old one must change too:

```sh
gdrv client import --profile <new> --from-profile <old>
gdrv login --profile <new>
gdrv profiles remove <old>
```

### Scope

The full `drive` scope is the default; Google lists it as restricted, so an
unverified project shows an "unverified app" screen at each consent.

## Addresses

```text
gdrive:<profile>/<folder id>[/<path>]
```

- `<profile>` is a profile `login` made.
- `<folder id>` is the part of a folder's URL after `/folders/`, or the `id`
  that `ls` prints for it. `root` is My Drive.
- `<path>` is a path of names below that folder.

Anything that does not start with `gdrive:` is a local path; write
`./gdrive:x` for a local file of that name. A trailing `/` on a destination
means "into this folder": `gdrv cp a.txt gdrive:home/root/inbox/` writes
`inbox/a.txt` and makes `inbox` if it is missing.

File commands take the profile from the address. A `--profile` given with one
must name the same profile, or the command is exit 2. `cp` and `mv` do not
work between two profiles: copy the file down from one and up to the other,
each with its own address.

## File commands

| Command | What it does | Listing | Schema |
|---|---|---|---|
| `ls <address> [-R]` | One level: folders and files. `-R`: every file below, by path. Each item has its Drive id, the id of the folder it is in (`parent`), and each file its size, modified time and md5. Items that share a name are each listed | `--listing`, default `whole` | `drive-entry-list/v1` |
| `stat <address>` | One item: its id, the id of the folder that holds it (`parent`), size, modified time, md5, and whether this account owns it, has shared it and may share it. A file or folder is also addressed by its id alone (`gdrive:<profile>/<id>`). Read only | `whole` | `drive-item/v1` |
| `permissions list <address>` | Who may open an item: each grant's type, role, email or domain and source (`direct`, `inherited` from a folder above, or `unknown`), `link_sharing`, and `can_share`. Read only: nothing is shared or unshared | `whole` | `drive-permission-list/v1` |
| `cat <address>` | One file's bytes on stdout. With `--json`, the content as UTF-8 text or base64. `--export FORMAT` prints one of Google's own documents converted (`txt`, `md`, `html`, `pdf`, `docx` for Docs; `xlsx`, `csv` for Sheets; `pptx` for Slides); Drive keeps no md5 of an export, so it is not checked, and the output says so: with `--json`, `md5` is left out and an `export` object holds `format`, `mime_type`, `from` (the Google type) and `md5_checked: false`. A file's own id (`gdrive:<profile>/<id>`) reads that file. `--range` and `--ranges-from` print [parts of a file](#parts-of-a-file) | `whole` | `drive-file/v1` |
| `cp <source> <destination>` | A file or a tree, local to Drive or Drive to local. `--export FORMAT` downloads one Google document converted, owner-only, with the format's extension when the destination is a directory; `--json` adds the same `export` object. A file's own id (`gdrive:<profile>/<id>`) downloads that file | `whole` | `drive-copy/v1` |
| `mv <source> <destination>` | Move or rename a file within one folder id's tree | `whole` | `drive-move/v1` |
| `rm <address>...` | Move files to the Drive trash, recoverable there for 30 days. A file's own id (`gdrive:<profile>/<id>`) trashes that file, as `cat` and `cp` read it: the way to one of two files that share a name | `whole` | `drive-trash/v1` |
| `rmdir <address>...` | Move empty folders to the Drive trash; one holding anything is refused (reason `not_empty`) | `whole` | `drive-rmdir/v1` |
| `mkdir <address>` | Make a folder and any missing parents | `whole` | `drive-mkdir/v1` |
| `md5sum <address>` (alias `hashes`) | The md5 Drive holds for a file, or for every file below a folder | `--listing`, default `whole` | `drive-hash-list/v1` |
| `duplicates <address>` | Every name that two or more items share in one folder | `--listing`, default `whole` | `drive-duplicate-list/v1` |

### Listings

Drive holds two kinds of item that have no bytes of their own: Google's own
documents (Docs, Sheets, Slides) and shortcuts. A listing decides what
happens to them.

| Listing | Google documents | Shortcuts |
|---|---|---|
| `whole` (default) | Listed as type `document`, with no md5 | Followed to their targets; a shortcut to a folder is walked. A write through one is refused (exit 2, reason `shortcut`) |
| `bytes` | Left out | Left out |

Every command that writes uses `whole`, so nothing is written onto, through or
beside a shortcut without notice. The read-only commands `ls`, `md5sum` and
`duplicates` take `--listing bytes` to see only files with bytes.

### Who may open an item

`permissions list` reads grants; it never changes one. Drive's own answer says
where a grant comes from when it gives one. Otherwise the folder above's
grants decide, one more request: a grant the folder above also holds, at the
same role or higher, reaches the item from it. When the folder above is out of
this sign-in's sight, the source is `unknown`. `link_sharing` lists the grants
of type `anyone` and `domain`, with whether each shows in search.

Drive may refuse to list grants to an account that may not change them: exit 3,
reason `permissions_hidden`. Signing in again does not change that: branch on
`reason`, and ask the item's owner. `can_share` says which one this is. Under
the `drive.file` scope an item this Cloud project's clients did not make or
open is exit 4, as it is for every command.

### Parts of a file

`cat` reads byte ranges of a file without downloading the rest, such as one
member of a large zip:

```sh
gdrv cat gdrive:home/1Synthetic_zip --range -65536            # the last 64 KiB
gdrv cat gdrive:home/1Synthetic_zip --range 102400-307199     # 200 KiB from the middle
gdrv cat gdrive:home/1Synthetic_zip --ranges-from ranges.txt  # one range a line; `-` is stdin
```

- **A range** is `START-END` with both ends included, counted from 0 as in
  HTTP; `START-` to the end of the file; or `-N` for the last N bytes. Repeat
  `--range` for more than one.
- **The output** is the ranges' bytes in the order given, with nothing between
  them. Split it by the lengths you asked for: a range is never cut short.
- **Many ranges go in one run.** Up to 8 requests run at once, and at most
  64 MiB is held in memory. Nothing is written to disk. Each range is at least
  one request, so ask for neighbouring parts as one range.
- **A part is not checked by md5.** Drive's md5 covers the whole file. gdrv
  checks that Drive sent exactly the bytes asked for, and that the file is the
  same revision after the last byte as before the first.
- **Use the output only when the exit code is 0.** Bytes are printed as they
  arrive. A file that changed meanwhile is exit 5, reason `file_changed`: read
  its size and offsets again. A dropped connection goes on from the byte it
  reached.
- **A range past the file's end** is exit 2, reason `range_beyond_end`, and
  nothing is printed. That includes `-N` on a file shorter than N bytes, and
  the error names the size.
- **`--json`** takes one range of at most 16 MiB. In `drive-file/v1`, `size` is
  the range's length, `md5` is left out, and a `range` object holds `start`,
  `end`, `file_size` and `md5_checked: false`.

`--range`, `--ranges-from` and `--export` exclude each other.

### Copying

- **Unchanged files are skipped.** Every file's md5 is compared with the
  other side's before anything is written.
- **Changed files need `--force`.** A file already there with other bytes
  refuses the whole copy before anything is written (exit 2, reason
  `existing_differs`). With `--force`, Drive replaces the file in place, so
  it keeps its id and revisions.
- **Every write is read back.** Uploads are checked against the md5 Drive
  reports afterwards. Downloads are checked against Drive's md5 and written
  owner-only (`0600`, directories `0700`).
- **Google documents are skipped on download.** They have no bytes to copy,
  and `skipped_documents` counts them.
- **A download refuses unsafe names.** A Drive item named `..`, or with a
  `/` in its name, could otherwise leave the local directory. So could two
  items that land on one local path (`A.txt` and `a.txt` on macOS). gdrv
  refuses them before anything is written (reason `unsafe_name`).
- **Trees go several files at a time.** Uploads run 4 at a time and
  downloads 8, after every missing folder is made once. `--transfers N`
  (1 to 8) lowers that, and uploads never go past 4: Drive takes about three
  writes a second per user. The first failure stops the copy, and what was
  copied before it stays.
- **Copies within Drive are not supported.** `mv` moves a file within one tree.

### Confirmation

Only `rm` and `rmdir` ask before they act. Without a terminal, or with
`--json`, they need `--force` and are otherwise exit 6, before any keychain
read or request. A profile that is not configured is exit 2 first. `cp` and
`mv` never overwrite without `--force`. `mkdir` keeps a folder that is already
there.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Done |
| 1 | Something else failed, such as an unsafe name, two items sharing a name, or a keychain dialog that was denied (reason `key_not_read`; from `auth key` it is 3) |
| 2 | Usage: a bad address, a refused overwrite, a write through a shortcut, a folder that is not empty, a range past a file's end, a missing or unknown profile |
| 3 | Auth: the profile is not signed in, the sign-in was refused or revoked, the keychain refused or did not answer (reason `key_not_read`), the stored sign-in is another Google account's (reason `account_mismatch`), or Drive will not list who may open an item (reason `permissions_hidden`, where a new sign-in does not help) |
| 4 | Not found |
| 5 | Google's API failed, a write did not read back, a file changed while its ranges were read (reason `file_changed`: discard the output), this process cannot reach the keychain (reason `keychain_unreachable`), or another gdrv held a lock too long. Nothing stored is lost: run it again |
| 6 | Confirmation required (`rm` or `rmdir` without `--force`) |

With `--json`, an error is one document on stdout:
`{"error": {"code", "message", "reason", "remedy"}}`. `reason` is set when a
script can act on it: `existing_differs`, `occupied`, `google_document`,
`not_exportable`, `export_format`, `export_too_large`,
`range_beyond_end`, `file_changed`, `not_a_file`,
`shortcut`, `not_empty`, `unsafe_name`, `duplicate_name`,
`permissions_hidden`, `no_credential`, `keychain_unreachable`,
`vault_key_unusable` (gdrv's keychain key is lost or damaged: follow the
`remedy`, which names the commands to run, also from `auth key`),
`key_not_read` (the keychain did not give the key: nothing is lost, and the
command works once its dialog is allowed; a denied dialog is exit 1, but 3
from `auth key`, and any other case is 3, so branch on the reason), and `account_mismatch` (nothing was sent:
the profile was signed in to another account while the command ran, so run it
again; or its record and its stored sign-in name different accounts, as after a
sign-in that was cut off, and each run says this until `gdrv login --profile
<NAME> --account <EMAIL>`).

## Other commands

`config path` and `config show` print where gdrv keeps its files; gdrv has no
settings of its own. `info` describes the CLI (`cli-info/v1`), `completions
<shell>` prints a completion script, and `self-update` installs the latest
release.

## Environment

| Variable | Effect |
|---|---|
| `GDRV_KEYCHAIN_WAIT` | Seconds a keychain read waits for its dialog to be answered. The default is no limit at a terminal and 60 seconds without one; after that, exit 3, reason `key_not_read`. Do not run the command again at once: each run raises another dialog |
| `NO_COLOR` | No color |
| `GDRV_KEYCHAIN_SERVICE` | Test only: the keychain service that holds the vault's key |

No variable names a profile. `GDRV_DRIVE_PROFILE`, which gdrv 0.3 read, is
covered under [Upgrading from 0.3](#upgrading-from-03).

## Upgrading from 0.3

Sign-ins carry over: 0.4 reads the profiles, the vault and the keychain item
0.3 wrote, under the same names, so there is no new login. As after any
upgrade, macOS may ask once whether the new binary may read the vault's key.

What a caller may have to change:

- **`GDRV_DRIVE_PROFILE` is no longer read.** Pass `--profile <NAME>`. A
  command that needs the flag and runs without it while the variable is set is
  exit 2, and the error names the variable. File commands and commands that
  need no profile ignore it.
- **`auth key` needs `--profile <NAME>`.**
- **An address on an unknown profile** is exit 2 for `rm` and `rmdir` without
  `--force` too, which was exit 6.

To go back, install 0.3 again. 0.3.1 has no release, so build it from commit
`5ae6903` with `make install`; the 0.3.0 release works too but has no
`auth key`. Either reads what 0.4 wrote, so nothing is restored or signed in
again. 0.4 leaves one more file, `~/.config/gdrv/drive.json.lock`, which holds
nothing and which 0.3 ignores.
Do not run both versions at once while signing in or removing profiles: 0.3
takes no lock on `drive.json`, so one of two changes made at the same moment
can be lost.

## Security

The OAuth client and the tokens are stored in gdrv's vault, encrypted under a
key held in one keychain item. They never appear in argv, logs or output.
[SECURITY.md](SECURITY.md) covers this, the refresh lock, and what `--revoke`
ends.

## Docs

- [docs/drive.md](docs/drive.md): how gdrv maps onto Drive, and the traps.
- [AGENTS.md](AGENTS.md): working on this repo.
- [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), [CHANGELOG.md](CHANGELOG.md).

## License

Copyright (C) 2026 Caleb Piekstra. Licensed under the GNU Affero General Public
License, version 3 only (AGPL-3.0-only); see [LICENSE](LICENSE). Releases up to
and including v0.1.1 were published under MIT OR Apache-2.0.
