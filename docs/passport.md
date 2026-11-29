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
| Account session and authenticated linking | `src/account/` |
| Card, placement and collection model | `crates/elaris-core/src/passport/card.rs` |
| Persistence (`passport.json` in the profile) | `src/storage/store.rs`, `src/storage/worker.rs` |
| Shared state, editor, export jobs | `src/app/passport.rs` |
| Rendering, dialogs, PNG export | `src/ui/passport/` |
| Colours | `PASSPORT_*` in `src/ui/theme.rs` |

The stamp PNGs are embedded with `include_bytes!`, so every build on every platform carries them.
They're decoded once, on first use. The Passport itself is laid out natively in Rune, and the
on-screen card and the exported image are drawn by the same function from the same `Card`.

## Security boundary

**Local Passport data is not a trusted security boundary.** Elaris is open source. Anyone can edit
their own `passport.json` or build to show stamps they weren't given, and that only changes what
their own browser shows. This is an accepted limitation, and Elaris doesn't encrypt or obfuscate
the file to prevent it.

**What must never happen** is an unofficial stamp reaching an authenticated Elaris account. So the
model keeps two kinds of record apart:

| Record | Where | What it proves |
|---|---|---|
| **Local stamps** (`stamps`) | Recorded by the browser. The Orbit is added at creation. | Nothing. Never carried to an account. |
| **Entitlements** (`entitlements`) | Signed by an Elaris stamp authority, stored exactly as issued. | Official once verified. The server maintains account ownership independently. |

- The card draws The Orbit and stamps whose entitlement verifies. Local records of exclusive stamps
  (for example from older development builds) are kept in the file but never drawn.
- Verification status is always derived from the entitlement and never stored as a flag.
- The browser never holds a signing key. `entitlement::PRODUCTION_KEYS` is empty until production
  keys are provisioned, so every exclusive stamp fails closed. Test keys exist only in test code.
- An exported PNG is a souvenir, not proof. It contains only the public `Card`: never the Passport
  UUID, account identifiers, entitlement payloads or credentials.

## Stamps

| Stamp | ID | Issued |
|---|---|---|
| The Orbit | `the_orbit` | By the browser, when the Passport is created. The only local stamp. |
| Early Supporter | `early_supporter` | Signed entitlement for verified waitlist members who joined before public release. |
| First Light | `first_light` | Signed entitlement for verified private alpha participants. Never awarded for running an alpha build. |
| Founding 100 | `founding_100` | Signed entitlement for the first 100 verified waitlist supporters. |
| First Orbit | `first_orbit` | Signed entitlement during the public launch window (server-defined). |
| Anniversary I | `anniversary_1` | Signed entitlement on the first anniversary of the public release, not of an installation. Later years add `anniversary_2` and so on as catalogue entries with `Category::Anniversary(n)`. |
| Contributor | `contributor` | Signed entitlement, awarded manually by the Elaris team. |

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

## Optional Clerk accounts

Settings → Account opens Clerk in the system browser. Linking sends only the local Passport UUID
to the authenticated website API. The server identifies the user from the Clerk OAuth token and
owns the association. Appearance, name, artwork, local membership date and stamps stay in the
local Passport. The local creation date is unverified.

Account-issued entitlements are kept in the active account cache and added only to the displayed
card and collection when they verify for the associated local UUID. Signing out clears the cache
from view. Local Passport data and PNG export continue independently.

The website currently needs durable storage for account associations and official stamp ownership.
See [Optional Elaris accounts](accounts.md) for the API contract, setup and future manual redemption.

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
- The local Passport works without network access. Optional account operations use the Elaris API.
