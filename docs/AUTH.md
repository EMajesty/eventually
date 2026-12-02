# EVE SSO and character authorization

M013 optional industry access uses read-only
`esi-characters.read_blueprints.v1` and
`esi-industry.read_character_jobs.v1`. Enable and reauthorize explicitly;
existing functionality works without them. No industry write scope is used.

## Registering EVENTUALLY

Create your own application in the [EVE Developers portal](https://developers.eveonline.com/applications). Do not use another application's identity. Choose the native/desktop application type that permits Authorization Code with PKCE and register this redirect URI exactly:

    http://localhost:8765/callback

Configure the resulting public client ID; no client secret belongs in EVENTUALLY:

```toml
[auth]
client_id = "YOUR_REGISTERED_CLIENT_ID"
redirect_uri = "http://localhost:8765/callback"
credential_storage = "secure-file"
private_context_enabled = false
```

The host, port, path, and spelling must equal a registered redirect. The port and path are configurable, but changing either also requires changing the developer registration. Run `:login`; EVENTUALLY binds the loopback callback before opening the system browser. If the browser cannot be opened, the authorization view reports the URL rather than accepting a weaker flow. `Esc` cancels.

## Requested capabilities

M003 requests only these read scopes: `esi-location.read_location.v1`, `esi-location.read_ship_type.v1`, `esi-location.read_online.v1`, `esi-skills.read_skills.v1`, `esi-skills.read_skillqueue.v1`, `esi-wallet.read_character_wallet.v1`, `esi-assets.read_assets.v1`, `esi-industry.read_character_mining.v1`, and `esi-markets.read_character_orders.v1`. Wallet balance, journal, and transaction endpoints use the character-wallet scope. M012 optionally adds `esi-fittings.read_fittings.v1` after explicit capability enablement; it reads saved fittings, not the active fit, and no fitting-write scope is requested. Missing grants remain unavailable. Use `:auth scopes` and `:auth renew` after changing registered permissions.

M007 optionally requests `esi-ui.write_waypoint.v1` only when
`navigation.waypoint_enabled = true`. Existing users enable it deliberately and
run `:auth renew`; all read-only functionality remains usable without it. See
[NAVIGATION.md](NAVIGATION.md) for confirmation and write-failure semantics.

## Security model

Discovery comes from `https://login.eveonline.com/.well-known/oauth-authorization-server`. Authorization uses a cryptographically random state and PKCE verifier with S256. The callback accepts one bounded request from loopback, matches the exact path and state, and never logs its authorization code. Access tokens must be RS256-signed by a current discovered JWKS key, unexpired, issued by the discovered issuer, addressed to both the configured client ID and `EVE Online`, and have a `CHARACTER:EVE:<id>` subject. JWKS is refetched for each validation, which handles signing-key rotation conservatively.

The HTTP client disables redirects so bearer tokens cannot cross origins. Private ESI cache keys contain the character ID and authorization context but never tokens. Concurrent refreshes for one character share a lock, and rotated refresh credentials are atomically persisted before use.

`secure-file` is an explicit fallback for Hyprland/NixOS systems without a Secret Service. Files live under the XDG state directory, the directory is mode `0700`, files are mode `0600`, and replacement uses an atomic rename. This protects against other unprivileged users, not malware or a compromised account. Back up or encrypt the filesystem as appropriate. `keyring` configuration fails explicitly in this build rather than silently downgrading. `:logout confirm` removes the active credential. Revoke the application separately in EVE account settings if compromise is suspected.

Private character context is disabled by default and is not attached to Codex merely because a character is authorized. Tokens, headers, callback parameters, and credential files are never AI context.

## Reference implementation review

The native Rust design was informed by these MIT-licensed sources, inspected on 2026-12-02:

- `ErikKalkoken/eveauth` revision `eff2db27d774393649de619941d83ba953902712`: `client.go` (listener-before-browser, PKCE, token exchange and refresh), `jose.go` (issuer/audience/subject/scope validation), and `tmpl/authorized.html`.
- `ErikKalkoken/evebuddy` revision `559f633baf47036983d0264ed0b98255efb01612`: `internal/app/characterservice/token.go` (refresh single-flight and persistence), `internal/xgoesi/tokenrefresher.go` (bounded 401 retry), `internal/app/storage/charactertoken.go` (transactional token/scope update), and `internal/app/sso.go`.

No Go code, OAuth client identity, assets, or runtime dependency was copied. The [official SSO documentation](https://developers.eveonline.com/docs/services/sso/) and current discovery metadata take precedence.

## Troubleshooting

- “set auth.client_id”: register an application and configure its client ID.
- “cannot bind”: another process owns the callback port; stop it or register/configure another loopback port.
- “state did not match”: abandon the flow and retry; never bypass this check.
- “signing key not found”: retry once in case keys rotated, then verify system time and SSO availability.
- revoked or missing scopes: run `:auth renew`; if still invalid, `:logout confirm` and authorize again.

Real SSO tests are manual and require the project owner's registered application. CI uses in-memory credentials and loopback fixtures only.
