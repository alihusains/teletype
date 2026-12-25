# RevenueCat integration architecture (proposal)

Date: 2026-12-25
Status: **superseded in part (2026-12-25).** The product is still sold as a
subscription at the lowest price in the market, but there is **no Teletype
server**: billing runs in the app's own webview through RevenueCat's Web SDK
(`@revenuecat/purchases-js`) with the public web key. See D057 in
`.agents/brain/PROJECT_BRAIN.md` and `ui/src/lib/revenuecat.ts`. The sections
below that describe a Cloudflare Worker, D1, a webhook or a session token are
history, not the plan.

## 0. The live catalog (created 2026-12-25 with `rc`)

| Thing | Id / value |
|---|---|
| Project | `proj4ee1e759` (Teletype) |
| App | `app186cdd5612` (Teletype (Web Billing), type `rc_billing`, USD) |
| Stripe account | `acct_1T92BpGle4ZqgTGD` (claimable, created with the app) |
| Entitlements | `entl3cfe4f7659` = `pro`, `entl7b30f85d7f` = `cloud` |
| Offering | `ofrng87d5ebc5eb` = `default`, is current |
| Public key, production | `rcb_XfTdjYZsJISCNyofCTgCeXjlkxWY` |
| Public key, sandbox | `rcb_sb_TuNQflxBsyTYmrwzYdPAETxIE` |

Four packages, each with one product, prices verified by `rc offerings verify`:

| Package / product | Duration | Price |
|---|---|---|
| `pro_monthly` | P1M | USD 2.99 |
| `pro_yearly` | P1Y | USD 23.99 |
| `pro_cloud_monthly` | P1M | USD 5.99 |
| `pro_cloud_yearly` | P1Y | USD 49.99 |

All four products are attached to `pro`, so a cloud buyer also gets Pro. The
two `pro_cloud_*` products are also attached to `cloud`, which is what makes
the app show `pro_cloud` instead of `pro`.

App side: the public key goes in `TELETYPE_REVENUECAT_WEB_KEY`, in
`<data dir>/billing.json`, or is baked in at build time with the same variable.
A sandbox key is in this Mac's `billing.json` for testing.

## 1. The constraint that shapes everything

RevenueCat has **no macOS or Windows desktop SDK**. Its SDKs target iOS,
Android, Flutter, React Native and the web. Its own community answer for a
Tauri macOS app says the only supported approach is the **REST API**, with
native purchases handled by the app itself.

So for Teletype the shape is:

```
Teletype (Tauri, Rust + React)
   │  1. sign in: email one-time code, or device code, in the system browser
   ▼
Teletype service (Cloudflare Worker + D1)
   │     accounts, sessions, entitlement mirror
   │  2. checkout: service opens RevenueCat Web Billing (Stripe) for that account
   ▼
RevenueCat Web Billing checkout (hosted)
   │  3. user pays; RevenueCat fires a webhook at our service
   ▼
Teletype service  ── secret RevenueCat key ──▶  RevenueCat REST v1
   │  4. service writes the entitlement row, signs a grant
   │     (account id, tier, expiry, issued-at)
   ▼
teletype-entitlements crate  → local cache, 14-day offline grace
```

The app never holds a secret and never holds a licence key. It holds a session
token for the account, and it keeps the last signed grant on disk so a flight
with no network does not turn Pro off.

Open facts, updated 2026-12-25:

1. ~~Does a public RevenueCat Web Billing key allow read-only subscriber
   lookup from a client?~~ **No longer blocking.** The app asks our own service
   with the session token; only the service holds the secret key. That is the
   required shape anyway, so the answer cannot change our design.
2. ~~Does Web Billing support a lifetime purchase?~~ **Moot.** There is no
   lifetime plan. Two subscriptions only.
3. Does the browser redirect back to the app work on both OSes? The custom URL
   scheme is registered on macOS by `Info.plist` and on Windows by the NSIS
   installer. **Untested.** Fallback that needs no scheme: the app polls its
   own service every 2 s for 5 min after opening checkout.
4. **New:** does the service pass the store's receipt check for a desktop
   purchase? Web Billing checkout returns to our return URL with a session id,
   so the service must confirm the purchase with RevenueCat before it writes
   `pro`. **Must be tested before launch.**
   ▼
teletype-entitlements crate  → local cache, 14-day offline grace
```

## 2. Why not the alternatives

| Option | Verdict |
|---|---|
| RevenueCat mobile SDK | Not available for desktop. Does not apply. |
| `revenuecat-rs` community crate | Pure-Rust REST client, runs on desktop, but it is a third-party wrapper with no vendor support. Read it before depending on it. |
| Paddle or Lemon Squeezy directly | Handles EU VAT and one-time sales well. Fewer moving parts for a solo seller. RevenueCat can also take Paddle as a billing engine, so this is not either/or. |
| Stripe direct + our own licence server | Most work, most control. Only worth it at real volume. |

Recommendation: start with RevenueCat Web Billing (Stripe). Add Paddle as a
second billing engine if EU VAT registration becomes a problem.

## 3. What gets gated

One table, in one place, in `teletype-entitlements`:

| Feature key | Free | Pro | Why this line |
|---|---|---|---|
| `dictation.core` | yes | yes | Never gated. The product's reason to exist. |
| `cleanup.deterministic` | yes | yes | Runs before any model; gating it would make Free a demo. |
| `dictionary`, `autotext`, `history`, `insights` | yes | yes | Local, cheap, and part of the trust story. |
| `polish.local.basic` | yes | yes | One small model (S1-mini class). Matches Superwhisper's free local mode. |
| `polish.local.premium` | no | yes | Larger models (Qwen3 4B class), per-app choice. |
| `style.per_app_routing` | no | yes | Built; a visible "it knows my apps" feature. |
| `learning.loop` | limited | yes | Free keeps manual corrections; Pro gets the automatic bandit. |
| `command.mode` | no | yes | Built, and the clearest "advanced" story. |
| `file.transcription.batch` | single file | queue | `transcribe_file` exists today. |
| `cloud.polish` | no | `pro_cloud` only | Only part with a per-use cost. Text only, never audio. |
| `support.priority` | no | yes | Cheap to honour, expected at this price. |

Tiers: `free`, `pro` ($2.99/mo, $23.99/yr) and `pro_cloud` ($5.99/mo,
$49.99/yr). `pro_cloud` includes everything in `pro`. There is no lifetime
tier, so no non-consumable product is needed. The table is data in
`crates/teletype-entitlements/src/tier.rs`, and a test fails if a `Feature` has
no row.

Rules:

- A gate hides a feature. It never breaks a take, never blocks a paste, and
  never loses text.
- The gate is evaluated once at the command boundary in Rust, not in each
  React screen. The UI asks `get_entitlements` and draws from that.
- No gate may sit inside the pipeline's fallback path.

## 4. The `revenuecat/` sub-project

```
revenuecat/
  README.md                 what this is, how to run it, what is not here
  schema/
    products.json           product ids, prices, tiers, store mapping
    entitlements.json       the feature table above, machine-readable
    feature-gates.md        human explanation of every row
  worker/
    src/index.ts            Cloudflare Worker: holds the secret key
    wrangler.toml           routes, no secrets committed
    test/                   request/response fixtures, mock RevenueCat
  docs/
    setup.md                dashboard steps: project, app, products, offering
    privacy.md              exactly what the licence call sends
    runbook.md              refunds, chargebacks, "my Pro is not active"
  fixtures/
    grant-active.json       a signed active grant
    grant-expired.json
    grant-free.json
```

The directory holds **no secret**. The RevenueCat secret key lives in the
Worker's environment, and the Worker's URL plus a shared HMAC secret live in the
app build config.

## 5. Rust crate: `crates/teletype-entitlements`

```rust
pub enum Tier { Free, Pro }

pub struct Grant {
    pub user_id: String,      // random UUID, generated on first run
    pub tier: Tier,
    pub expires_at: Option<i64>,
    pub issued_at: i64,
    pub source: Source,       // RevenueCat | Manual | Mock
}

pub trait EntitlementSource {
    fn fetch(&self, user_id: &str) -> Result<Grant, EntitlementError>;
}

pub struct LicenseState {
    grant: Option<Grant>,
    checked_at: i64,
    grace_days: u32,          // 14
}

impl LicenseState {
    pub fn tier(&self, now: i64) -> Tier { /* grace + monotonic guard */ }
    pub fn is_allowed(&self, feature: Feature, now: i64) -> bool { /* table lookup */ }
}
```

Properties:

- No Tauri dependency, no network in the crate. `teletype-core` stays platform
  free, so this is a sibling crate, not a module inside core.
- A `MockSource` for every test. The whole table is testable without RevenueCat.
- Cache file: `~/Library/Application Support/com.teletype.app/entitlement.json`
  (Windows: the app data dir). Signed grant, written atomically, quarantined if
  corrupt, same as `settings.json`.
- Clock tamper: if `now` is before `issued_at`, treat the grant as expired but
  keep Free working. Do not lock the app.

## 6. Privacy contract (must be in the README before release)

The entitlement call sends, and only sends:

- the account's session token, over TLS. The service maps it to the account.
- the app's own build number, so the service can answer "update needed".

Signing in is the only place an email is typed. It is stored by the service as
an account login and is never put in the grant, the cache file or any log.

It never sends audio, transcripts, app names, window titles, dictionary
contents, or crash data. The free tier makes **zero** calls. The call happens on
launch, on activation, and on a manual "check now". Not on a timer.

`docs/plans/2026-12-25-revenuecat-integration.md` §6 is the source for the
public privacy note.

## 7. UX states (Licence screen)

| State | What the user sees | What works |
|---|---|---|
| Unknown (first run) | "Free. Everything local is on." + "See Pro" | Free |
| Active Pro | Tier, renewal date, "Manage" link | All |
| Expired | "Pro ended on <date>. Free features still work." + Renew | Free |
| Offline, inside grace | "Pro active. Last checked <n> days ago." | Pro |
| Offline, past grace | "Pro paused until we can check. Free features work." + Retry | Free |
| Check failed (server error) | Same as offline-in-grace; never a scary error | Pro, if cached |

## 8. Test plan

- Unit: tier transitions, grace boundary (day 14 vs 15), clock going backwards,
  corrupt cache, missing cache.
- Contract: `Feature` table has a test that every `Feature` variant has a row,
  so a new feature cannot be added ungated by accident. Same idea as the
  settings registry tally test.
- UI: Licence screen renders all six states; `settingsSearch` finds it.
- Manual: buy in test mode on macOS, buy on Windows, refund one, and confirm
  the app falls back to Free without losing data.

## 9. Open questions

- When to build the service: the account service (Worker + D1) is now part of
  the product, not optional, because entitlement is an account.
- Refund behaviour: RevenueCat marks the entitlement inactive; how fast the app
  notices matters for goodwill. "At next launch" is honest and simple.
- Trial: a 7-day Pro trial is now a server-side fact (the account exists), so
  it is cheap to add and hard to reset. Decide before building the Licence
  screen.
- Tools: the owner can drive RevenueCat through a `/revenuecat` CLI/MCP on the
  host. Use it to list products and read entitlements during setup. Do not
  paste its keys into the repo; `.env` only.
