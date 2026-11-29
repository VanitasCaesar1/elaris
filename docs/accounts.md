# Optional Elaris accounts

Accounts are disabled in standard alpha builds. This document applies to account development
builds compiled with `--features experimental-accounts`. Alpha users can use Passport entirely
offline without configuring Clerk.

Elaris opens the system browser for Clerk sign-in and sign-up. The same Clerk instance serves the
website and desktop, so an existing user keeps their identity. The stable account key is the Clerk
user ID. The local browser profile and Passport UUID are independent.

## Clerk Dashboard

1. Select the Clerk instance already used by the Elaris site. Use its development instance for
   development and its production instance for releases. Waitlist entries are distinct from Clerk
   users. Review the instance's sign-up restrictions and allow sign-up for the intended audience.
2. Enable Account Portal and leave its hosted OAuth consent and sign-in pages enabled. Copy its
   hosted user-profile URL, normally `https://<account-portal-host>/user`, for **Manage account**.
3. Under **OAuth applications**, register **Elaris Desktop**. Enable **Public** and **Require PKCE**.
   Register `http://127.0.0.1/callback` and allow `profile email offline_access`. Keep consent enabled.
   Copy the client ID and the OAuth application ID from this registration.
4. Under **OAuth applications → Settings → Access token format**, choose **Opaque access tokens**.
   This is an instance setting. Check other OAuth consumers before changing it.

The desktop uses authorization code with S256 PKCE and independent random state. Clerk permits
dynamic loopback ports for the registered IP-literal redirect. The one-shot listener validates the
host, path, state and issuer when supplied. It shuts down after completion, cancellation or three
minutes. The desktop sends the code and verifier directly to the configured HTTPS issuer. The API
receives opaque OAuth access tokens. Clerk website session JWTs and OIDC ID tokens are separate.
[Clerk loopback flow](https://clerk.com/blog/adding-clerk-auth-to-your-cli) ·
[Clerk OAuth settings](https://clerk.com/docs/guides/configure/auth-strategies/oauth/how-clerk-implements-oauth)

## Configuration and deploy

Load [the public environment example](accounts.env.example) into the build environment before
running Cargo or the release build. Builds without these settings retain local browsing and Passport.
Use a separate Clerk development client and HTTPS website preview for real development sign-in.
The website needs the following Vercel environment variables.

| Variable | Value |
| --- | --- |
| `CLERK_SECRET_KEY` | Existing instance secret, server only |
| `ELARIS_DESKTOP_CLIENT_ID` | Public desktop OAuth client ID |
| `ELARIS_DESKTOP_OAUTH_APPLICATION_ID` | OAuth application ID for grant revocation |
| `VITE_CLERK_PUBLISHABLE_KEY` | Existing website waitlist configuration |

The companion `elaris-landing` project contains Vercel Functions under `api/v1`. Deploy these
functions with the existing site. The hosted Account Portal handles sign-in, consent and profile
management. No custom website callback route is required. Vite alone runs the client site. Use
Vercel's function runtime or an HTTPS preview for the API.

The server verifies the opaque token using Clerk's Backend API for the configured instance and
checks its desktop client ID, granted scopes, expiration and revocation before using the verified
subject. The Clerk API secret stays in the website function. The revocation endpoint forwards the
presented grant credential to Clerk's app-scoped revocation API. Serve all API responses with
`Cache-Control: no-store` and keep authorization headers out of request logging.
[Clerk token verification](https://clerk.com/docs/guides/configure/auth-strategies/oauth/verify-oauth-tokens) ·
[Clerk grant revocation](https://clerk.com/docs/reference/backend/oauth-applications/revoke-token)

## Desktop lifecycle

A single account worker per profile restores credentials in the background and serializes sign-in,
refresh and API requests. It refreshes before access expiry and retries authorization once after a
rejected access token. Rejected grants require sign-in again. Temporary failures show the offline
state with previously confirmed data where available. The settings screen updates when the worker
publishes changes.

Refresh credentials and cached account data live together in macOS Keychain, Windows Credential
Manager or Linux Secret Service. The key includes the desktop build channel, Clerk issuer and
client, API origin and local profile path. Access tokens are held in memory. A failed secure-store
write leaves an in-memory session. On Linux, persistence requires an accessible Secret Service
provider in the desktop session.

Sign-out hides the active account and its entitlements immediately, clears the saved credential,
and attempts to revoke the OAuth grant. If revocation fails after local cleanup, the desktop still
signs out locally and reports the failure. The system browser's separate Clerk cookie may remain
signed in. To switch accounts, sign out in Elaris, then use the desired Clerk identity in the system
browser before signing in again. Local browsing data and Passport customisation survive sign-out.
Private windows have no desktop account context.

## API and Passport storage

| Route | Contract |
| --- | --- |
| `GET /api/v1/account` | Returns `user_id`, `name`, `email`, nullable `passport_id`, and `passport_link_available` |
| `POST /api/v1/passport/link` | Accepts only `passport_id` and returns the updated account. Conflicting links return 409 |
| `GET /api/v1/passport/stamps` | Returns authoritative `stamp_ids` and signed `entitlements` for the account's associated Passport |
| `POST /api/v1/account/revoke` | Accepts this client's grant credential in the Authorization header and returns 204 on revocation |

The website has no durable account database. The Passport handlers require a production
`PassportStore` adapter. Until one is wired, they return 503 for linking and stamp retrieval.
Use a transactional relational database attached to the existing website deployment. The minimum
persistence contract is:

- A link table with stable Clerk user ID as primary key and a unique, non-null Passport UUID.
  Insert atomically. A repeated pair succeeds. A different Passport for the same account or the
  same Passport for a different account returns conflict. Recovery or reassignment needs a separate
  authorised operation. A submitted UUID identifies the local Passport and does not prove possession.
- An ownership table keyed by Clerk user ID and stamp ID. Only privileged server operations can
  create ownership. Read from this table for the authenticated subject.
- When entitlement issuance is introduced, store issuance records by entitlement ID with account,
  stamp and Passport UUID. Return only current entitlements for that account's associated Passport.

The desktop sends only its UUID at link time. It keeps official entitlements in the active account
cache, checks their recipient and Ed25519 signature, and uses them for display without modifying
the local Passport file. Cached signed entitlements can be verified offline. Revocation requires a
server check. Until a production verification key is provisioned, exclusive entitlements fail closed.

Future manual redemption should use an authenticated request that atomically consumes a unique
code and inserts account ownership. Recovery on a new device must authorise a new association
and issue fresh entitlements for that Passport from the ownership records. Browser synchronisation
can reuse the account worker's authenticated request path and needs its own data and encryption design.

## Development verification

Use a development Clerk instance and the API preview to exercise sign-up, existing sign-in,
restart restoration, grant revocation, offline recovery and account switching. Inspect Account in
light and dark appearance. Verify that an existing Passport retains its UUID, artwork, chosen name
and local stamps. An actual linking round trip also requires the durable store adapter.
