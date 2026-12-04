# Public beta readiness

This is the release gate for a public beta. Alpha features, CI, and release packaging are not
evidence that a gate has passed. Record a dated result and the tested commit or artifact beside
each gate before changing its status. `Open` means evidence is missing; it does not mean the
feature is absent. This checklist is maintained here while the Linear workspace is at capacity.

## Security and stability

| Gate | Status | Evidence required |
| --- | --- | --- |
| Sandbox boundaries and engine security updates | Open | Review the Elaris/Ladybird process and sandbox configuration; confirm the pinned Ladybird revision and security update policy. Record findings and fixes. |
| TLS and certificate handling | Open | Exercise valid, expired, hostname-mismatched, untrusted, and client-certificate cases on supported platforms. |
| Website permission prompts | Open | Verify prompt origin, allow/deny, persistence, revocation, and private-session behavior for every supported permission. |
| Private browsing and profile isolation | Open | Re-run isolation checks against the release artifact, including storage, cookies, downloads, permissions, workers, and cleanup after the last private window closes. Existing background: [private browsing](private-browsing.md). |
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
