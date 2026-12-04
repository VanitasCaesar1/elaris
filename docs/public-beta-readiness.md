# Public beta readiness

This is the release gate for a public beta. Alpha features, CI, and release packaging are not
evidence that a gate has passed. Record a dated result and the tested commit or artifact beside
each gate before changing its status. `Open` means evidence is missing; it does not mean the
feature is absent. This checklist is maintained here while the Linear workspace is at capacity.

## Security and privacy audit — 2026-12-04

Audit baseline: repository commit `c6ad4ffe55110bf8221aa3c84958059af9ba4167` plus the focused
working-tree fixes described below; pinned upstream Ladybird
`d4ba069f0c797b92e549fe87b01fc1a517a70b2f`; Apple Silicon macOS. Rust unit tests and the headless
bridge smoke test ran without opening native windows. “Source inspection” below means the code was
reviewed; it does not establish runtime behavior.

### Validated behavior and fixes

| Area | Evidence | Result |
| --- | --- | --- |
| Private history and search | `cargo test --locked private_omnibox_does_not_read_normal_history_or_send_queries_to_history_search` | Passed. Private omnibox suggestions no longer read normal-profile history, completions do not use it, and typed private queries are not queued for history search. |
| Private cookies, storage, permissions, downloads and cleanup | `ctest --test-dir build/cpp-ladybird --output-on-failure -R '^elaris_ladybird_download_smoke$'` | Passed on macOS. The loopback fixture verifies normal/private cookie and local-storage separation, private-session sharing, per-view session storage, private microphone/camera decisions, fresh permission state after reset, private download-list separation, removal of unfinished download staging, and retirement of private RequestServers. Completed private downloads remain on disk by design. |
| Private persistence and transfers | `cargo test --locked private_tab_handoff_keeps_both_windows_out_of_the_session_registry` (see `src/app/transfer.rs`) | Rust regression coverage verifies same-mode private transfer does not add either window to saved session state. Source inspection confirms history writes and session snapshots return early for private windows, and transfer preparation rejects private/ordinary mismatches. Last-window destruction and live UI behavior still need release-artifact verification. |
| Profile and config directory permissions | `cargo test --locked existing_browser_data_directories_are_restricted_to_the_current_user`; `cargo test --locked broadly_accessible_symlinked_data_directory_fails_closed` | Passed on macOS. Existing Unix app/profile/config directories are tightened to `0700`; a broadly accessible symlink target fails closed without changing its permissions. Atomic config/session/bookmark/passport files are created as `0600` on Unix by source inspection. |
| Website permission defaults | Source inspection of `bridge/src/bridge.cpp`; `cargo test --locked private_site_controls_use_the_view_without_changing_saved_site_settings`; bridge smoke test above | Implemented four Elaris-managed capabilities (camera, geolocation, microphone, notifications). Unsupported future capability names are now cancelled by default. Prompt routing tracks the active document, top-level origin and decision generation; stale navigation or changed decisions cancel the pending prompt. Prompt flows and OS permission revocation have not been runtime-tested here. |

### Source inspection findings and limits

- **Process sandboxing is supplied by Ladybird, not Elaris.** At the pinned revision, WebContent
  applies its platform sandbox before accepting its browser IPC connection. Linux source installs
  no-new-privileges, filesystem allowlists and seccomp restrictions; macOS source applies a
  Seatbelt profile with scoped paths and declared system services. Elaris' sandbox-disable switch
  is read only in debug builds. This is source evidence; the release process tree and sandbox
  behavior have not been independently exercised on both platforms.
- **IPC isolation remains a release blocker.** The pinned Ladybird
  [security policy](https://github.com/LadybirdBrowser/ladybird/blob/d4ba069f0c797b92e549fe87b01fc1a517a70b2f/SECURITY.md)
  explicitly says the browser and helper processes do not yet treat every WebContent request as
  untrusted. A compromised renderer may therefore reach insufficiently validated browser/helper
  IPC. Elaris' C ABI owner-thread and argument checks do not harden Ladybird's internal IPC.
  Remediation: Ladybird must validate and authorize untrusted requests at every process boundary,
  add boundary regression/fuzz coverage, and Elaris must pin and retest a revision with that work
  complete. Do not ship a public beta on the current pin.
- **TLS and certificates are Ladybird behavior.** Pinned RequestServer code configures certificate
  verification, host-name checking, rejected-certificate reporting and a certificate warning flow.
  Elaris has no separate TLS verifier. Valid, expired, hostname-mismatched, untrusted, exception,
  proxy and client-certificate cases were not exercised at runtime; source inspection cannot pass
  this gate.
- **Navigation and local files.** Elaris accepts `http`, `https`, `file` and `elaris` address
  schemes. The local-file boundary depends on Ladybird's request path and process sandbox; no
  adversarial file/subresource test was run. Cross-origin permission prompts, navigation
  invalidation and OS camera/microphone/location/notification denial need runtime coverage.
- **Clipboard.** Ladybird's clipboard API source gates reads on focused documents and transient
  activation (with a user-initiated paste path) and writes on transient activation. This is separate
  from Elaris' persisted website permissions and does not use its permission prompt. Clipboard
  read/write isolation and gesture behavior were not runtime-tested.
- **Stored data and diagnostics.** Elaris writes history, sessions, site permissions, settings,
  bookmarks and passport data under the local profile/config directories; no Elaris website
  password or passkey vault was found. Private downloads intentionally leave completed files on
  disk and are disclosed in the privacy notice. The performance capture normalizer uses an
  explicit field allowlist; all 13 `tools/perf/test_frame_capture.py` tests passed, including
  checks that captured URLs and source paths are excluded. This audit did not establish that every
  engine stderr message, crash assertion, support bundle or future diagnostic excludes private URLs
  and page content.
  No Elaris crash-report upload path was found in the reviewed code. Diagnostic redaction and a
  user-facing issue-reporting flow remain unverified.
- **Engine updates.** Elaris pins Ladybird to a fixed commit. Upstream documents security fixes on
  master and backports to its latest release branch, but no Elaris advisory monitoring, review
  cadence, supported-pin window or emergency security release procedure was found. The pin must
  be reviewed and updated under a documented Elaris policy before public distribution.

### Remaining security blockers

1. Replace the pinned Ladybird revision with one whose WebContent-to-browser/helper IPC boundaries
   treat renderer messages as untrusted, with regression evidence.
2. Define and operate Elaris' Ladybird security advisory monitoring, pin review cadence and
   emergency release process.
3. Run the TLS/certificate matrix and local-file boundary tests on release builds for supported
   macOS and Linux configurations.
4. Exercise every supported website permission prompt for origin display, cross-origin requests,
   allow/deny, persistence, revocation, stale navigation, private mode and OS-level denial.
5. Verify private window destruction, diagnostics/log redaction, crash recovery and session
   restoration against release artifacts. Document unsupported password/passkey behavior publicly.

### Validation note

`cargo check --locked`, `cargo clippy --locked -- -D warnings`, `cargo fmt --check`,
`./elaris cpp-format`, locked manifest metadata validation, the 13 diagnostic-normalizer tests and
the headless Ladybird smoke test passed. The full `cargo test --locked` run passed 500 tests and
ignored one GPU-dependent test, but failed
`app::tests::settings::internal_pages_open_a_context_menu_with_page_actions`; that failure
reproduced when run alone. It exercises the existing internal-page context-menu path, separate from
the permission regression in the same test module. The suite is not currently fully green.

## Security and stability

| Gate | Status | Evidence required |
| --- | --- | --- |
| Sandbox boundaries and engine security updates | Blocked | Source inspection found Ladybird's pinned security policy says every WebContent request is not yet treated as untrusted. See the dated audit above; fix upstream IPC validation, pin it, and define Elaris' security-update policy. |
| TLS and certificate handling | Source inspected; runtime open | Pinned RequestServer verification and certificate-warning code was inspected. Valid, expired, hostname-mismatched, untrusted, exception, proxy and client-certificate tests remain required. |
| Website permission prompts | Partial | Four managed permission kinds and default-cancel handling for unsupported kinds are implemented; stale document/decision checks were inspected, and private camera/microphone state has headless bridge coverage. Full origin, OS-denial, navigation and prompt UI runtime coverage remains open. |
| Private browsing and profile isolation | Partial | The dated audit records passing headless storage/download isolation and Rust history, permission and transfer checks. Release-artifact verification, last-window destruction, workers, logs/diagnostics and cross-platform cleanup remain open. Existing background: [private browsing](private-browsing.md). |
| Crash recovery and session restoration | Open | Force-quit during browsing and persistence; verify recovery, closed-tab behavior, active tab, ordering, and no loss or resurrection of saved data. |
| Failed cross-window tab transfer | In progress | The regression test `failed_merge_save_restores_tab_and_leaves_source_open` covers failed final-tab merge persistence in [transfer.rs](../src/app/transfer.rs): the original session snapshot and active tab return, the live surface is retained, the destination does not own the tab, and the failed-save path remains intact. The focused test passed locally; broader transfer and session-recovery coverage remains open. Tracked upstream as [#366](https://github.com/elarisbrowser/elaris/issues/366). |
| Everyday site compatibility and sign-in | Open | Test Google, YouTube, GitHub, Gmail, Reddit, Discord, and representative sign-in flows on release builds. Record failures and unsupported features. Explicitly document password manager and passkey limitations. |

## Distribution and first launch

| Gate | Status | Evidence required |
| --- | --- | --- |
| Signed and notarized macOS installer | Open | Verify the exact public DMG signature, notarization ticket, checksum, clean install, first launch, and uninstall/reinstall behavior on a clean supported Mac. Packaging procedure: [release](release.md) and [macOS signing](macos-signing.md). |
| Linux runtime | Open | Keep Linux out of public downloads until the exact packages pass runtime checks on supported real Wayland and X11 desktops, including GPU and media behavior. Xvfb packaging smoke tests are insufficient. |
| Updates and security releases | Open | Implement and verify signed updates with separate channels ([#331](https://github.com/elarisbrowser/elaris/issues/331)), or publish a safe manual update procedure and security release policy. |
| First-launch onboarding | Open | Complete and verify the public-beta onboarding flow ([#351](https://github.com/elarisbrowser/elaris/issues/351)). |
| Default-browser setup | Open | Verify setup, success, cancellation, and recovery on macOS and Linux ([#323](https://github.com/elarisbrowser/elaris/issues/323)). |
| Bookmark import and export | Open | Verify HTML import/export, folders, duplicate handling, and malformed input ([#326](https://github.com/elarisbrowser/elaris/issues/326)). |
| Public release information | Open | Prepare download page, verified checksums, known limitations, privacy information, issue reporting instructions, and redacted diagnostics. |

## Release candidate

| Gate | Status | Evidence required |
| --- | --- | --- |
| Alpha tester candidate | Open | Give the exact candidate artifact to existing alpha testers; record platform, commit, scenarios, and regressions. |
| Critical regressions | Open | Resolve or explicitly block release on all critical security, stability, data-loss, installation, and compatibility findings. |
| Owner approval | Open | Record the release owner's approval for the exact candidate commit and artifacts before public release. |

## Release decision

**Do not publish a public beta while any gate above is open or in progress.** Framework refactors and
speculative optimisations are outside this gate. Keep the current compositor.
