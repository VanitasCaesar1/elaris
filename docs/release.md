# Release procedure

The [Release workflow](../.github/workflows/release.yml) builds macOS (Apple Silicon) and Linux (x86_64 and ARM64) with Ladybird.

| Trigger | macOS signing | Result |
| --- | --- | --- |
| Manual `test` (default) | No credentials; verifies the signing plan | Unsigned test artifact; no release |
| Manual `release` on `main` with `allow_public_signed_artifact` | Developer ID, notarization and stapling | Signed test artifact; no release |
| Version tag from `main` | Developer ID, notarization and stapling | Draft pre-release; publish after review |
| Trusted canary on `main` | Developer ID, notarization and stapling | Rolling canary pre-release |

Signed-in readers of this public repo can download Actions artifacts until expiration, even if
there is no published release. Use a private delivery path for invited testers only.

## Cut a release

1. Set the version in `Cargo.toml`, then merge it to `main` with CI green.
2. Tag the commit with a version such as `v0.1.0-alpha.1` and push the tag.
3. Wait for the `Release` workflow. `verify` runs formatting, Clippy and tests, then the platform jobs build,
   smoke-test and package macOS, Linux x86_64, and Linux ARM64. The macOS signing job needs the protected `apple-signing` environment
   and fails if any Apple credential is missing or invalid.
4. Download each artifact's `.sha256` file and check it. Also validate the macOS DMG's stapled ticket, then run the
   browser from its archive on a clean machine; see [macOS code signing and notarization](macos-signing.md).
5. Publish the draft on GitHub, with release notes listing the limitations of the tested builds.

## Manual updates and security releases

Until Elaris has a signed updater, users update from the versioned GitHub Release linked by the official Elaris site:
quit Elaris, download the newest platform artifact and its `.sha256` file, verify the checksum, then install or extract
the new version over the old application. Keep the profile directory intact. For macOS, also verify the app signature
and Gatekeeper assessment after mounting the DMG:

```sh
shasum -a 256 -c Elaris-<version>-macos-arm64.dmg.sha256
codesign --verify --deep --strict --verbose=2 /Applications/Elaris.app
spctl --assess --type execute --verbose=2 /Applications/Elaris.app
```

On Linux, verify the archive checksum before extraction:

```sh
sha256sum -c Elaris-<version>-linux-x86_64.tar.gz.sha256
```

The Linux checksum is published beside the archive and is not a detached publisher signature. Linux remains out of
public beta downloads until its runtime gate and distribution trust requirements are met. Do not use nightly or
Actions artifacts for a security update.

Elaris reviews Ladybird advisories and upstream security fixes weekly, and reviews the pinned engine and native
dependency changes monthly. Critical fixes trigger a patch release as soon as the fix and targeted tests are ready;
the release notes name affected Elaris versions, the fixed version and the Ladybird revision. The complete cadence,
triage priorities, pin mapping and emergency release steps are in [Ladybird security maintenance](ladybird-security-maintenance.md).

## Fast rebuilds

Each architecture keeps its own pair of exact caches:

- **Patched Ladybird engine.** A hit skips native compilation and restores only runtime helpers, shared
  libraries, resources and macOS signing entitlements, never CMake or Ninja state. The key covers the Ladybird pin,
  bridge and patches, native build tooling, app version embedded in LibWebView, portable CPU flags, runner ABI and
  the Chromium HSTS preload data. Edits limited to Rust, signing, or documentation do not invalidate this cache.
- **Elaris executable.** An exact hit skips the release Cargo build. The key covers the Elaris commit and channel,
  Rust toolchain and build settings, and exact native engine key. The cached binary is checked against the bridge
  bytes, executable mode, architecture and checksum. The commit is embedded in the binary, so even a docs-only commit
  needs a new Elaris executable, but should still reuse Ladybird when its inputs match.

Release jobs still create fresh bundles, smoke-test the packaged browser and run the usual signing, notarization
and packaging checks. They never cache a signed DMG, credentials, or a final bundle. Release-source checks still run.

A missing, disabled or rejected exact cache falls back to building, using the usual compiler and vcpkg archives
when available. Use **Actions → Caches** to remove a bad exact key before warming it again; GitHub cannot overwrite
an existing key. After a Ladybird pin change, re-audit upstream mutable inputs and update the audited pin in
`tools/elaris_cli/release_engine.py` to reenable exact caching. If the HSTS fetch is unavailable, Release still builds.

Prime shared caches with a manual Release on trusted `main` without publishing. Independent tags cannot share one
another's caches. The first run for new keys is cold, and runner/SDK or preload changes can invalidate prior caches.
`BUILD-INFO.txt` records whether each component was built or reused and its producer run when available.

## Before tagging: third-party notices

`THIRD_PARTY_NOTICES.md` covers the Rust crates and the bundled C++ components of both platforms. The Linux bundle is
built in the container, so its vcpkg metadata is staged out of the container's volumes first:

1. Build the x86_64 bundle with `./elaris linux-build --arch amd64`, or `./elaris linux-test --arch amd64`.
2. Stage its library list and vcpkg metadata into `build/notices-inputs/x64-linux-dynamic` (read-only from the build
   volumes; see the commit that added the Linux notices for the exact `docker run` command).
3. Regenerate the notices on the host with `./elaris bundle` run on macOS and `python3 tools/notices.py`, then check
   that `python3 tools/notices.py --check` passes.

## Versions

Releases use SemVer pre-release tags such as `v0.1.0-alpha.1`. `Cargo.toml` carries the same version, and the release
artifacts and `BUILD-INFO.txt` use the tag. The macOS bundle also records the full semantic version as
`ElarisVersion`. Bundles without Sparkle use the numeric version core in the Apple version
fields. Sparkle bundles use the semantic version for `CFBundleShortVersionString` and a
monotonic numeric mapping for `CFBundleVersion`. Sparkle starts only when the bundle
short version matches the version compiled into the executable.

## What each artifact contains

| Platform | File | Contents |
| --- | --- | --- |
| macOS, Apple Silicon | `Elaris-<version>-macos-arm64.dmg` | `Elaris.app`: browser, Ladybird helpers, resources, and linked libraries, Developer ID signed and notarized; the DMG ticket is stapled |
| Linux, x86_64 | `Elaris-<version>-linux-x86_64.tar.gz` | A prefix tree: `bin/elaris`, `libexec/` helpers, `lib/` libraries, `share/` resources, desktop entry and icons |
| Linux, x86_64 | `Elaris-<version>-linux-x86_64.AppImage` | Portable AppImage built from the same tested prefix tree, with Ladybird resources and bundled libraries |
| Linux, ARM64 (aarch64) | `Elaris-<version>-linux-aarch64.tar.gz` | Same bundle layout as Linux x86_64, built natively for ARM64 |
| Linux, ARM64 (aarch64) | `Elaris-<version>-linux-aarch64.AppImage` | Portable ARM64 build for 64-bit ARM Linux, including compatible VMs on Apple Silicon |

On Linux, run `uname -m` if you are unsure which to choose. Use the `aarch64` download when it prints `aarch64`
and the `x86_64` download when it prints `x86_64`. The macOS DMG does not run inside a Linux VM.
The ARM64 build is checked under Xvfb; this does not validate Wayland GPU presentation in a VM or on physical hardware.

Each package comes with a `.sha256` checksum and a `BUILD-INFO.txt` that records the Elaris commit, the pinned Ladybird
commit, and the toolchain used. Elaris UI is built from the Elaris commit itself.

## Limitations of this release process

- macOS releases target Apple Silicon only. Signed distribution requires the Apple Developer membership and protected
  `apple-signing` secrets described in [the signing guide](macos-signing.md); release signing intentionally fails closed
  until those credentials are configured.
- Intel Macs and 32-bit ARM Linux are not supported for the alpha. The signing script discovers Mach-O
  architectures at runtime and does not assume arm64.
- The minimum macOS version is 14.4, the lowest version Ladybird supports.
- Linux needs a Vulkan driver at run time, which the system's GPU driver or Mesa provides.
- Both Linux bundles are built natively on Ubuntu 24.04 and the workflow checks that bundled ELF files require no newer than glibc 2.39.
  This matches the Ubuntu 24.04 baseline in Ladybird's pinned release matrix. Older distributions such as Debian 12 and
  RHEL 9 remain outside the supported baseline. The release workflow smoke-tests the relocated bundle under Xvfb; real
  Wayland and X11 desktop verification is still needed.
- Linux support targets both Wayland and X11 sessions. Neither has been tested on a real desktop yet.
- The pinned Ladybird revision is recorded in `BUILD-INFO.txt`. It must be pinned before tagging.

## Automatic update development

[#331](https://github.com/elarisbrowser/elaris/issues/331) / ELARIS-296 tracks automatic updates.
The `elaris-updater` crate provides the platform-independent state model and semantic-version
policy. The browser's native About page and sidebar display a shared snapshot. The manual release procedure above still applies to distribution builds without an update feed.

To preview the one-click flow, start a debug build and click **Update Elaris** above the sidebar
footer. **Settings → About** shows release details, progress, and preview-only preferences.

```sh
ELARIS_UPDATE_PREVIEW=available cargo run --locked --features update-preview
```

- `automatic` downloads in the background and stops at **Restart to update**.
- `manual` starts idle. Use **Check for updates** in About.
- `downloading`, `verifying`, `ready`, and `up-to-date` start partway through the flow.
- `download-failure`, `verification-failure`, `read-only`, and `failed` inject a one-time failure
  at download, verification, preparation, and installation respectively. Click **Retry update**
  to repeat the flow successfully.

Preview installation leaves the running process and files alone. The preview is excluded from
release builds even when the Cargo feature is enabled.

```sh
cargo test --locked -p elaris-updater
cargo test --locked --features update-preview ui::updates
```

On a native Linux host, the updater crate's tests also cover type 2 AppImage header, file
ownership, links, permissions, and mount validation. The read-only discovery code checks
the running bundle layout and FUSE mount and captures the image's device and inode. A
future replacement operation must establish the target's identity and writability separately.

Production validation remains open. macOS requires isolated Developer ID-signed and
notarized install-and-relaunch tests. Linux requires authenticated TUF metadata, safe AppImage
replacement, and isolated writable and read-only AppImage installs. Validate native install
and relaunch on each supported architecture before enabling publication.

### macOS Sparkle 2

Elaris opts into Sparkle at build and packaging time. The pinned Sparkle 2.10.1 framework
contains arm64 and x86_64 slices with a macOS 12.0 minimum. Elaris retains its macOS 14.4
minimum. The Objective-C driver uses Sparkle's scheduler, download and installer, and sends
state events to the shared Rust service. The native sidebar and About page use that service.
Automatic checks default to six hours and automatic downloads default to enabled. Both preferences are saved under `[updates]` in the existing Elaris configuration. The
driver applies them to Sparkle and keeps Sparkle's independent automatic-install mode off.

A download initiated by the update button carries restart consent through preparation. A
background download does not request termination. Sparkle can finish a prepared update when
the browser quits normally. An explicit restart runs Elaris's existing page-unload and session
shutdown hooks, including a confirmation when a browser download is active. Sparkle owns
bundle replacement and relaunch.

The application requires an HTTPS appcast, an embedded Ed25519 public key, a signed appcast,
and archive verification before extraction. The pinned version's fallback to unsigned feeds
after prolonged signature failure is disabled. Use a separate feed and signing key for each
release channel. Rust rejects releases outside the installed semantic-version channel.
Sparkle 2.10.1 predates appcast bundle-identifier binding. Use Sparkle's archive validation
and Developer ID identity checks, and keep test and production keys separate.

#### Isolated developer test

Run these commands from the repository. The script uses the pinned SDK tools to sign the
archive and appcast with a disposable development key. It creates two ad hoc signed bundles
and verifies their signatures. It prints two commands for serving the feed on loopback and
opening the older fixture. The script itself opens no windows. Add `--probe` to exercise the native driver through
verification and preparation in a windowless process. The probe declines installation and
checks that the older fixture remains installed.

```sh
work=$(mktemp -d "${TMPDIR:-/tmp}/elaris-sparkle.XXXXXX")
python3 packaging/macos/sparkle.py fetch "$work/sdk"
python3 packaging/macos/sparkle-fixture.py "$work/fixture" --sdk "$work/sdk"
```

Run the two printed commands in separate terminals. In the fixture, open Settings → About,
turn automatic downloads off, and select **Check for updates**. Click **Update Elaris** and
verify that the fixture relaunches advertising 0.1.0-alpha.6 in Software updates. Repeat with
automatic downloads enabled and verify that the prepared update waits at **Restart to
update**. The fixture's data is stored beside the installed test bundle and survives relaunch.
The fixture excludes Ladybird. Use a Developer ID-signed staging build with a separate test
profile to validate real browsing session restoration and interruption handling.

For a rejection test, prepare another fixture before opening it, then append a byte to the
ZIP in its feed directory. Follow the same check and download steps. The fixture should
report verification failure and preserve the older executable. The fixture preparation also
checks rejection using Sparkle's signature tool without running either bundle.

#### Owner configuration and staging

Allocate an offline keychain account for the channel. The first command creates its key
and the second prints only the public key. Back up any exported private key offline with
restricted access. Keep the private key out of the build environment and repository.

```sh
"$work/sdk/bin/generate_keys" --account elaris-alpha
"$work/sdk/bin/generate_keys" --account elaris-alpha -p
```

Set `ELARIS_SPARKLE_SDK` to the fetched SDK directory, set
`ELARIS_SPARKLE_PUBLIC_KEY` to that public key, and set `ELARIS_SPARKLE_FEED_URL` to the
channel- and architecture-specific HTTPS appcast. Then run the existing `./elaris bundle`
and Developer ID signing/notarisation procedure. You can also run
`./elaris sign-macos --certificate /path/to/DeveloperID.p12` with those variables set.
The bundle command embeds the complete
framework with its version symlinks before signing. It uses Cargo for the Sparkle-linked
executable and can still reuse the exact cached Ladybird outputs. Existing Apple signing
environment secrets continue to apply. Reserve `SPARKLE_ED25519_PRIVATE_KEY` for the
protected update-publication environment if signing is automated. The current workflows
do not consume that secret or publish feeds.

Only after production signing, notarisation, and artifact verification, put the final
versioned DMG in a staging directory and generate its appcast with the corresponding key.
Sparkle supports DMGs. Validate the actual signed DMG with an isolated end-to-end test
before adopting it as the production update enclosure.

```sh
"$work/sdk/bin/generate_appcast" --account elaris-alpha --maximum-deltas 0 \
  --download-url-prefix "$VERSIONED_ASSET_BASE_URL" \
  -o "$SIGNED_DMG_DIRECTORY/appcast.xml" "$SIGNED_DMG_DIRECTORY"
"$work/sdk/bin/sign_update" --account elaris-alpha --verify "$SIGNED_DMG_DIRECTORY/appcast.xml"
```

The packaging script maps semantic versions to monotonic numeric bundle versions across
alpha, beta and stable. It rejects versions that exceed the numeric macOS bundle-version
fields and prerelease ordinals beyond 39. Keep staging keys and appcasts out of production builds. For a failed
update, use the verified signed DMG to replace the app manually. Coordinate key rotation
with Sparkle's Developer ID and Ed25519 rotation requirements and re-test the upgrade from
the last public version.

### Linux AppImage updater

The opt-in x86_64 and ARM64 backend uses `tough` for TUF root rotation, signature, expiration, rollback,
and target verification. Signed target records identify the version, channel, platform,
architecture, filename, size, and SHA-256. Keep the rollback datastore in the private Elaris
data directory. The client uses HTTPS without redirects, with bounded downloads and request
timeouts. Elaris verifies the full stream before staging it as a private, non-executable file.

Update installation requires a genuine mounted Type 2 AppImage and a user-owned writable
directory. Elaris checks the runtime mount descriptor and backing FUSE worker, alongside the
target device, inode, permissions, and link count. Restart waits for active downloads and
requires approval from every open window. The browser runs page-unload and session shutdown hooks, then checks the staged hash and original inode again,
atomically exchanges the files, and re-execs the same installed filename. A filesystem that
cannot atomically exchange files is unsupported. If durability fails after exchange, Elaris
retains the old executable in the private staging directory for manual recovery. Relaunch
failure leaves the verified replacement at its installed path.

#### Disposable Linux fixture

On x86_64 or ARM64 Linux with a working FUSE setup and an existing Elaris Linux prefix, prepare signed
AppImages and a loopback repository. These debug fixtures exercise the UI and updater with
isolated versions and an isolated profile. The loopback mode cannot be built in release mode.

```sh
work=$(mktemp -d)
python3 -m venv "$work/venv"
"$work/venv/bin/pip" install 'tuf==6.0.0' 'securesystemslib[crypto]==1.3.1'
"$work/venv/bin/python" packaging/linux/tuf-fixture.py "$work/fixture" \
  --prefix build/linux/Elaris --appimagetool /absolute/path/to/appimagetool
```

Run the two printed commands in separate terminals. For one-click consent, disable automatic
downloads in About, check for updates, and click **Update Elaris**. Confirm that the installed
filename is unchanged and About reports 0.1.0-alpha.6 after relaunch. Repeat with automatic
downloads and verify that the update waits for **Restart to update**. Use a fresh fixture and
replace the served AppImage with `repository/corrupt.AppImage` to exercise rejection. The
original executable should remain intact.

Production packaging stays opt-in. Provision a separate TUF repository per channel and
architecture with offline root and targets keys and short-lived snapshot and timestamp
metadata. Supply the public root with `ELARIS_LINUX_TUF_ROOT` and the HTTPS repository base
with `ELARIS_LINUX_TUF_REPOSITORY` at build time, and build with `--features linux-updates`
before packaging with `packaging/linux/make-appimage.sh`. The normal AppImage and its desktop
integration require no separate installer executable. Keep signing keys outside builds.
Native FUSE install and relaunch, verification of persisted preferences through a real update, and production signing and
publication remain release gates.

### Production update staging

Keep `ELARIS_ENABLE_UPDATE_BUILDS` unset while validating a release. Setting it to
`true` enables update-aware **alpha-tagged release builds** and a staged macOS appcast
artifact. It does not publish an appcast or TUF metadata. Sparkle-enabled and TUF-enabled
builds bypass the generic executable cache. The existing native engine caches retain their
separate architecture, toolchain, engine revision and build-input keys.

| Platform | Public GitHub repository variables |
| --- | --- |
| macOS Apple Silicon | `ELARIS_SPARKLE_ARM64_ALPHA_PUBLIC_KEY`, `ELARIS_SPARKLE_ARM64_ALPHA_URL`, `ELARIS_SPARKLE_ARM64_ALPHA_ASSET_BASE` |
| Linux x86_64 | `ELARIS_TUF_X86_64_ALPHA_ROOT`, `ELARIS_TUF_X86_64_ALPHA_URL` |
| Linux ARM64 | `ELARIS_TUF_AARCH64_ALPHA_ROOT`, `ELARIS_TUF_AARCH64_ALPHA_URL` |

Put the exported Sparkle signing key in `SPARKLE_ED25519_PRIVATE_KEY` in the existing
protected `apple-signing` environment. Keep the Apple signing and notarisation secrets there
as documented in [macOS signing](macos-signing.md). The signed workflow stages the appcast
and verifies its signature and DMG enclosure. The staged CI artifact still needs an isolated
install test with that exact notarised DMG.

For Linux, provide the complete signed public root JSON as the corresponding `ROOT` variable.
Generate and sign the root outside CI. Keep root keys offline and use separate signing keys
for targets, snapshot and timestamp. The local staging tool accepts one PEM key per online
role and checks every newly produced signature against the root. Keep the signing PEM files
in a private directory. The current workflow consumes no Linux private keys. Initialise
each channel and architecture separately from an offline trusted workstation:

```sh
python3 packaging/linux/init-tuf-root.py /private/arm64-alpha
```

Only `root.json` goes in GitHub variables or the public repository. Retain `root.pem`
offline and keep the other PEM files restricted to the signing operator.

```sh
python3 packaging/linux/stage-tuf.py /private/staged/alpha-arm64-next \
  --arch aarch64 --channel alpha --root /private/keys/arm64-alpha-root.json \
  --targets /private/keys/targets.pem --snapshot /private/keys/snapshot.pem \
  --timestamp /private/keys/timestamp.pem \
  --previous /private/published/alpha-arm64 \
  --artifact dist/Elaris-0.1.0-alpha.6-linux-aarch64.AppImage
```

Omit `--previous` only when establishing a new repository. For an expiry refresh, point
`--previous` at the latest generation and omit `--artifact`. Stage and verify a refresh
daily before the timestamp expires. Use the same operator-controlled workspace for each
repository. Staging locks that workspace and refuses to overwrite a destination. Always
refresh the previous generation before staging again. Scheduling and live publication
remain owner-side operations.

Suggested paths on the existing static HTTPS host are
`/updates/macos/alpha/arm64/appcast.xml`,
`/updates/linux/alpha/x86_64/`, and `/updates/linux/alpha/aarch64/`.
Point Sparkle at immutable versioned GitHub Release assets. The Linux updater currently
rejects redirects, so serve exact authenticated AppImage bytes from each TUF repository's
`targets/` directory. Publish the versioned root updates and targets first, then update the
timestamp or appcast last through an atomic static deployment. Maintain separate publication
locks for each architecture. An unsuccessful architecture build must leave its existing
feed alone.

Encrypt offline backups of the root and Sparkle keys, and test recovery before publishing.
Rotate TUF roots by publishing successive root versions signed by the preceding and new
root thresholds. Preserve those intermediate roots for older installations. In a compromise,
suspend publication, revoke the affected keys through the trusted root or follow Sparkle's
signed key-rotation procedure, and retest from the oldest supported installation.

Linux has native x86_64 and ARM64 build jobs. Their security test matrix uses
`ubuntu-24.04` and `ubuntu-24.04-arm`. Packaging checks the ELF architecture of the bundled
prefix and the final Type 2 runtime. The fixture command above works on either native
architecture. GPU acceleration, external display scaling, and genuine FUSE installation
and relaunch still require testing on each architecture. Software-rendered CI smoke tests
do not establish those runtime capabilities.
