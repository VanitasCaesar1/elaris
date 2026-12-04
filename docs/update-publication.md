# Production update publication

This guide is the single owner setup for signed production update feeds. The publisher
workflow and dry-run tests are implemented, but production feeds remain disabled: the
repository variable `ELARIS_ALLOW_FEED_PUBLICATION` must stay unset until the owner approves
the exact artifacts, public roots, signing keys, and hosted URLs. No production key is created
by this change.

Only alpha publication is wired today. Do not create beta, stable, Intel, or unvalidated ARM64
feeds by copying the alpha settings. Update binaries stay on immutable GitHub Releases; feed
metadata is served from static HTTPS storage. The workflow publishes Linux artifacts under
TUF `targets/`, so the metadata and exact artifact bytes are hosted together.

## Host and URL layout

Create a private S3 bucket and a CloudFront distribution with Origin Access Control. The
bucket must not be public. Configure HTTPS and let CloudFront honor origin cache headers. The
suggested public paths are:

| Feed | Public URL |
| --- | --- |
| macOS Apple Silicon alpha appcast | `https://updates.elarisbrowser.com/updates/macos/alpha/arm64/appcast.xml` |
| Linux x86_64 alpha repository | `https://updates.elarisbrowser.com/updates/linux/alpha/x86_64/` |
| Linux ARM64 alpha repository | `https://updates.elarisbrowser.com/updates/linux/alpha/aarch64/` |

The Linux URL is the repository base; the client requests `metadata/` and `targets/` beneath
it. Requests must return the objects directly over HTTPS without redirects or authentication.
Preserve all published versioned metadata and target objects. Set CloudFront to honor
`Cache-Control`: immutable metadata and targets are cacheable for one year; Linux
`metadata/timestamp.json` and the Sparkle `appcast.xml` must revalidate (`no-cache`). Do not
configure an invalidation or upload step that can remove old repository content.

## Signing keys

Use a separate Sparkle key and TUF repository root for each channel and platform/architecture
repository. Back up private material offline in encrypted storage before adding online keys
to GitHub. Never put private material in source, build variables, release artifacts, or logs.

### Sparkle alpha key

Run on a trusted Mac with the pinned SDK. These commands create a new key only when you
explicitly run them; store the exported key offline and upload its contents directly to the
protected environment secret.

```sh
work=$(mktemp -d "${TMPDIR:-/tmp}/elaris-sparkle-key.XXXXXX")
python3 packaging/macos/sparkle.py fetch "$work/sdk"
"$work/sdk/bin/generate_keys" --account elaris-alpha
"$work/sdk/bin/generate_keys" --account elaris-alpha -p
umask 077
"$work/sdk/bin/generate_keys" --account elaris-alpha -x "$work/sparkle-private-key"
```

Keep the printed public key. The exported file is private signing material; import it into
GitHub with `gh secret set` from a trusted terminal rather than copying it into a command
line:

```sh
gh secret set SPARKLE_ED25519_PRIVATE_KEY \
  --env update-publication-macos-arm64 < "$work/sparkle-private-key"
```

After verifying the backup and GitHub secret, remove the temporary export securely according
to the storage policy for that Mac. Sparkle's signing private key must remain recoverable for
updates to already-installed versions. Follow Sparkle's documented key-rotation procedure
before replacing the embedded public key.

### Linux TUF roots and online role keys

Create one trust root per repository. Keep `root.pem` offline; the publication environment
receives only the public `root.json` plus the targets, snapshot, and timestamp online role
keys. The command below generates disposable-looking but real key material, so run it only
after owner approval and back up each directory before uploading secrets.

```sh
work=$(mktemp -d "${TMPDIR:-/tmp}/elaris-tuf-keys.XXXXXX")
python3 -m venv "$work/venv"
"$work/venv/bin/pip" install 'tuf==6.0.0' 'securesystemslib[crypto]==1.3.1'
"$work/venv/bin/python" packaging/linux/init-tuf-root.py "$work/x86_64-alpha"
"$work/venv/bin/python" packaging/linux/init-tuf-root.py "$work/aarch64-alpha"
chmod -R go-rwx "$work"
```

Upload each `root.json` as a public GitHub environment variable and each online `.pem` as a
GitHub environment secret. Keep each architecture's set separate:

```sh
gh variable set ELARIS_TUF_ROOT --env update-publication-linux-x86_64 \
  < "$work/x86_64-alpha/root.json"
gh secret set ELARIS_TUF_TARGETS_PEM --env update-publication-linux-x86_64 \
  < "$work/x86_64-alpha/targets.pem"
gh secret set ELARIS_TUF_SNAPSHOT_PEM --env update-publication-linux-x86_64 \
  < "$work/x86_64-alpha/snapshot.pem"
gh secret set ELARIS_TUF_TIMESTAMP_PEM --env update-publication-linux-x86_64 \
  < "$work/x86_64-alpha/timestamp.pem"

gh variable set ELARIS_TUF_ROOT --env update-publication-linux-aarch64 \
  < "$work/aarch64-alpha/root.json"
gh secret set ELARIS_TUF_TARGETS_PEM --env update-publication-linux-aarch64 \
  < "$work/aarch64-alpha/targets.pem"
gh secret set ELARIS_TUF_SNAPSHOT_PEM --env update-publication-linux-aarch64 \
  < "$work/aarch64-alpha/snapshot.pem"
gh secret set ELARIS_TUF_TIMESTAMP_PEM --env update-publication-linux-aarch64 \
  < "$work/aarch64-alpha/timestamp.pem"
```

Also upload the same three Linux online role secrets to the matching `*-refresh` environments
listed below so scheduled metadata refreshes can run without an interactive approval. These
environments must allow deployments from `main` only. Keep manual publication environments
protected by required reviewers. The refresher has the same TUF signing keys, so protect
`main`, require review for workflow changes, scope its AWS role to its single architecture
prefix, and monitor the scheduled Actions run. TUF root private keys never go to GitHub.

## GitHub configuration

Keep the following repository variables unset/disabled until the owner has approved live
publication. Public values can be set with `gh variable set NAME --body VALUE`; never set a
private key as a variable.

| Scope | Variable | Value |
| --- | --- | --- |
| Repository | `ELARIS_ENABLE_UPDATE_BUILDS` | `true` only after update signing and client configuration are ready |
| Repository | `ELARIS_SPARKLE_ARM64_ALPHA_PUBLIC_KEY` | Sparkle Ed25519 public key printed by `generate_keys -p` |
| Repository | `ELARIS_SPARKLE_ARM64_ALPHA_URL` | Full HTTPS URL to the appcast above |
| Repository | `ELARIS_SPARKLE_ARM64_ALPHA_ASSET_BASE` | Versioned immutable GitHub Release asset base, ending in `/` |
| Repository | `ELARIS_TUF_X86_64_ALPHA_ROOT` | Complete x86_64 public `root.json` |
| Repository | `ELARIS_TUF_X86_64_ALPHA_URL` | x86_64 repository base URL, ending in `/` |
| Repository | `ELARIS_TUF_AARCH64_ALPHA_ROOT` | Complete ARM64 public `root.json` |
| Repository | `ELARIS_TUF_AARCH64_ALPHA_URL` | ARM64 repository base URL, ending in `/` |
| Repository | `ELARIS_ALLOW_FEED_PUBLICATION` | Leave unset; set to the exact string `approved` only after explicit publication approval |

Set `ELARIS_SPARKLE_ARM64_ALPHA_ASSET_BASE` to the immutable release URL prefix used by the
DMG, for example
`https://github.com/elarisbrowser/elaris/releases/download/v0.1.0-alpha.7/`. The DMG itself
must be uploaded to that exact release before the appcast can be published.

Create these GitHub Actions environments. Restrict every environment to `main`; enable
required reviewers on the three manual publication environments. Do not require a human
reviewer on the two scheduled refresh environments, or the daily timestamp can expire while
waiting for approval.

| Environment | Variables | Secrets |
| --- | --- | --- |
| `update-publication-linux-x86_64` | `ELARIS_UPDATE_AWS_ROLE`, `ELARIS_UPDATE_AWS_REGION`, `ELARIS_UPDATE_BUCKET`, `ELARIS_TUF_ROOT` | `ELARIS_TUF_TARGETS_PEM`, `ELARIS_TUF_SNAPSHOT_PEM`, `ELARIS_TUF_TIMESTAMP_PEM` |
| `update-publication-linux-aarch64` | same four variables, with the ARM64 root | same three ARM64 role keys |
| `update-publication-linux-x86_64-refresh` | `ELARIS_UPDATE_AWS_ROLE`, `ELARIS_UPDATE_AWS_REGION`, `ELARIS_UPDATE_BUCKET`, `ELARIS_TUF_ROOT` | `ELARIS_TUF_TARGETS_PEM`, `ELARIS_TUF_SNAPSHOT_PEM`, `ELARIS_TUF_TIMESTAMP_PEM` |
| `update-publication-linux-aarch64-refresh` | same four variables, with the ARM64 root | same three ARM64 role keys |
| `update-publication-macos-arm64` | `ELARIS_UPDATE_AWS_ROLE`, `ELARIS_UPDATE_AWS_REGION`, `ELARIS_UPDATE_BUCKET` | `SPARKLE_ED25519_PRIVATE_KEY` |

For each Linux architecture, the environment's `ELARIS_TUF_ROOT` must be the same JSON root
as that architecture's repository build variable. The workflow compares the parsed public
roots before staging, so it cannot publish metadata for a different trust root than the one
embedded in the released AppImage.

For AWS, create one OIDC role per environment. Trust only audience
`sts.amazonaws.com` and the exact subject
`repo:elarisbrowser/elaris:environment:<environment-name>`. Grant only S3 `ListBucket`,
`GetObject` (including `HeadObject`), and conditional `PutObject` on that environment's exact
feed prefix. Scope `ListBucket` with an `s3:prefix` condition. Do not grant `DeleteObject`,
public ACL changes, or bucket policy changes. The workflow enables `id-token: write` only in
publisher jobs and has no static AWS credentials.

The workflow environment secrets and the existing `apple-signing` environment are separate.
The macOS release build still needs the Developer ID and notarization secrets documented in
[macOS signing](macos-signing.md); it stages the signed appcast but does not publish it.

## Test before enabling publication

Run the disposable publication tests. They generate isolated keys, sign a local repository,
exercise an expiry refresh, reject corruption and wrong architecture, refuse equal-version
replacement, and simulate a racing publisher using an in-memory compare-and-swap store. They
do not contact S3 or touch production feeds.

```sh
work=$(mktemp -d "${TMPDIR:-/tmp}/elaris-publication-test.XXXXXX")
python3 -m venv "$work/venv"
"$work/venv/bin/pip" install 'tuf==6.0.0' 'securesystemslib[crypto]==1.3.1'
"$work/venv/bin/python" packaging/linux/test-publication.py
```

For a local signed generation, use `init-tuf-root.py` under a disposable directory, then run
`stage-tuf.py` with a fixture AppImage and the generated role keys. Verify it with
`publish-tuf.py` without `--publish`; that command performs no network writes. The Sparkle
dry-run validates a signed appcast and the exact DMG against the official `sign_update`
tool, without requiring AWS:

```sh
python3 packaging/macos/publish-sparkle.py \
  --feed /path/to/staged/appcast.xml \
  --dmg /path/to/Elaris-0.1.0-alpha.7-macos-arm64.dmg \
  --sdk /path/to/pinned/Sparkle \
  --key /private/path/to/sparkle-private-key \
  --public-key "$ELARIS_SPARKLE_ARM64_ALPHA_PUBLIC_KEY" \
  --feed-url "$ELARIS_SPARKLE_ARM64_ALPHA_URL"
```

Before the first release, test the exact signed and notarized DMG from the trusted release
run: `xcrun stapler validate`, `spctl --assess --type open`, the dry-run above, and an
isolated Sparkle install/relaunch using a disposable profile. A passing compile or a valid
ZIP fixture does not validate a DMG enclosure. Keep production feeds disabled until this
exact-artifact check and genuine Linux FUSE replacement/relaunch checks have passed.

Artifact check on 2026-12-04: the available draft `v0.1.0-alpha.4` Apple Silicon DMG passed
`xcrun stapler validate`, Gatekeeper assessment, and `codesign --verify --deep --strict`.
Its mounted `Elaris.app/Contents/Info.plist` reports version/build `0.1.0`, but has neither
`SUFeedURL` nor `SUPublicEDKey`. It is therefore not a Sparkle update enclosure; validate a
new Sparkle-configured, signed and notarized release DMG before enabling the appcast.

## Publish and refresh

After an immutable GitHub Release is published, use the successful signed release run's
staged appcast for macOS. Workflow dispatch is restricted to `main` and manual publication
waits for the environment reviewer:

```sh
gh workflow run update-publication.yml --ref main \
  -f platform=linux-x86_64 -f tag=v0.1.0-alpha.7
gh workflow run update-publication.yml --ref main \
  -f platform=linux-aarch64 -f tag=v0.1.0-alpha.7
gh workflow run update-publication.yml --ref main \
  -f platform=macos-arm64 -f tag=v0.1.0-alpha.7 -f sparkle_run=RUN_ID
```

`RUN_ID` is the trusted successful release workflow run which uploaded
`elaris-sparkle-arm64-alpha-staged`. Each architecture has a separate feed and publication
concurrency lock. Linux immutable metadata and targets are written first; the live timestamp
is switched last with an S3 ETag precondition. macOS verifies the old signed appcast and
replaces it with a conditional write only after the DMG signature, GitHub release digest,
notarization ticket, and Gatekeeper assessment pass. A failed job leaves the existing feed
pointer intact. Scheduled Linux refreshes fetch signed metadata only and validate retained
AppImages against S3's stored SHA-256 and length; they do not download or re-upload historical
binary assets. Do not manually edit or delete feed objects.

Once all artifacts and keys are approved, set the repository variable to enable the guarded
publisher. This single explicit opt-in is intentionally not performed by the workflow setup:

```sh
gh variable set ELARIS_ALLOW_FEED_PUBLICATION --body approved
```

The scheduled workflow refreshes the three Linux TUF role metadata sets every eight hours,
well before the one-day timestamp expiry. Review the scheduled run health. A missing or
expired trust root, missing key, failed signing operation, or failed object upload causes a
closed failure; it does not advance the live timestamp. macOS appcasts do not expire; publish
them only alongside a reviewed release.

## Recovery and rotation

If publication fails, leave the current feed in place, inspect the failed step without
printing secrets, and rerun with a fresh staged generation. Never restore an old timestamp or
lower TUF role version. Unreferenced immutable objects left by an interrupted upload are safe
and can be collected only after a separate retention review. The current publisher deliberately
rejects any TUF root change and a Sparkle key change (the old appcast must verify with the
configured key). It does not automate key rotation. Keep existing roots and keys while this
workflow is in use. Before rotating, add and review a staged process that emits each TUF root
version signed by the old and new thresholds, retains every intermediate root, and validates
upgrades from the oldest installed root; use Sparkle's documented signed-key rotation process
for macOS. If a key is compromised, stop publication, follow that platform's recovery
procedure, and test recovery before re-enabling the opt-in. Keep encrypted offline backups and
record who can restore them.
