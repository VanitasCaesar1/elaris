# Elaris Passport

The Passport is a personal membership card kept on this device. It's local, works offline and needs
no account. Open it from **Settings → About → Your Passport**.

## Where things live

| Responsibility | Location |
|---|---|
| Domain model, versioned file format, migration | `crates/elaris-core/src/passport/mod.rs` |
| Stamp catalogue | `crates/elaris-core/src/passport/stamps.rs` |
| Stamp artwork (bundled into the binary) | `assets/elaris-passport-stamps/0*.png` |
| Signed entitlements and verification | `crates/elaris-core/src/passport/entitlement.rs` |
| Card, placement and collection model | `crates/elaris-core/src/passport/card.rs` |
| Persistence (`passport.json` in the profile) | `src/storage/store.rs`, `src/storage/worker.rs` |
| Shared state, editor, export jobs | `src/app/passport.rs` |
| Rendering, dialogs, PNG export | `src/ui/passport/` |
| Colours | `PASSPORT_*` in `src/ui/theme.rs` |

The stamp PNGs are embedded with `include_bytes!`, so every build on every platform carries them.
They're decoded once, on first use. The Passport itself is laid out natively in Rune, and the
on-screen card and the exported image are drawn by the same function from the same `Card`.

## Security boundary

**Edit Passport** changes the display name, colour and artwork. **Share Passport** shows a
larger card with actions to copy or save a high-resolution PNG. Hover over the ink to see the
stamp's description and collection date.

| Stamp | How it is collected |
|---|---|
| The Orbit | Added when a Passport is created. |
| Anniversary | Recorded locally while Elaris is running during an explicitly configured public-release anniversary window. |

Alpha ships without a public release date or anniversary window. To enable a future anniversary,
set the official public release timestamp and an inclusive-start, exclusive-end UTC window in
`stamps.rs`. Each year uses its own catalogue entry. The browser records each award once and
keeps it across restarts. The clock is the device's clock. Private windows cannot earn awards.

The alpha card draws the local Orbit and earned local anniversary stamps. Other catalogue assets
and signed records are preserved for future versions. Local records do not grant official
ownership. Ed25519 remains available for future official awards, and the browser has no stamp
signing key.

## Entitlement format (version 1)

```text
version     u32     entitlement format (1)
id          string  unique per entitlement (dedup, future revocation)
stamp       string  stamp ID
passport    string  recipient Passport UUID
issued_at   u64     seconds since the Unix epoch
key_id      string  signing key (allows rotation)
issuer      string  stamp authority
signature   64 B    Ed25519 over the signed payload (hex in JSON)
```

The signed payload is `"elaris-passport-entitlement\0"` followed by `version`, `id`, `stamp`,
`passport`, `issued_at`, `key_id` and `issuer` in that order. Strings are a big-endian `u32` byte
length followed by UTF-8, and integers are big-endian. Every field has exactly one encoding, so no
two entitlements share a payload.

Verification checks the format version, field encoding, that the stamp is catalogued and exclusive,
a trusted issuer, a known key ID for that issuer, the recipient Passport, and the signature
(`verify_strict`). Keys rotate by adding a new `TrustedKey` and later removing the old one.

**Deferred: ownership keys.** Format 1 binds an entitlement to the Passport UUID only. When stamp
redemption is built, a later format adds a Passport ownership public key. Its private half will
live in the platform credential store (Keychain on macOS, Secret Service on Linux) and will never be
in `passport.json` or exports. Redemption will use it to prove possession of the Passport. Account
recovery must not depend on copying that private key between devices: the server reissues
entitlements to a recovered Passport.

## Future accounts and signed awards

The account feature is excluded from default alpha builds. The browser can create, personalise
and share a Passport offline. The [account architecture](accounts.md) describes the experimental
Clerk setup and future authoritative ownership.

## Storage and privacy

- `passport.json` sits beside the profile's other data and is written atomically with mode `0600`.
  It's kept separate from session and settings files, and from any future general sync of
  bookmarks, favourites, tabs, workspaces or settings.
- On first launch the Passport gets a random version 4 UUID, the neutral name "Explorer" and The
  Orbit. Elaris never reads the OS user name or other personal details.
- A file that can't be read is moved to `passport.unreadable.json` and replaced. A file from a newer
  Elaris is left untouched for that run. Neither stops the browser from starting.
- Format 1 files from development builds migrate on load: IDs are renamed and every old stamp
  record becomes an unofficial local stamp. Nothing becomes official.
- Private windows show the Passport but can't change it.
- The Passport makes no network requests in standard alpha builds.
