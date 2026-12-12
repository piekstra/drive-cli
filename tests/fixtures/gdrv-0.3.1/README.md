# What gdrv 0.3.1 writes at a sign-in

Made by the 0.3.1 binary's own test harness: profile `home` signed in to
pk-cli-drive's fake Drive server. Every value is synthetic, the client and the
tokens included; none works anywhere but on that fake.

| File | In a home directory |
|---|---|
| `drive.json` | `~/.config/gdrv/drive.json` |
| `vault/` | `~/.config/gdrv/vault/`: the sealed client and token, and the key id |
| `key.bin` | The vault key's 32 bytes, which on a Mac are in the keychain |

`tests/profiles.rs` reads them with the current binary.
