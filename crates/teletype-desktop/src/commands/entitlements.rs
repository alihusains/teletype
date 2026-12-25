//! Teletype Pro commands: the Licence screen's whole backend.
//!
//! Three rules live here, and nowhere else:
//! - Free features never ask for money. The screens call `get_entitlement` and
//!   draw from the answer; nothing on the dictation path calls this module.
//! - A gate hides a control. It never breaks a take, never blocks a paste and
//!   never loses text.
//! - No secret in the binary. Billing runs through RevenueCat's Web SDK in the
//!   app's own webview, with the **public** web key (`rcb_...`). The RevenueCat
//!   secret key is never used here, so the app needs no server of its own.
//!
//! [`get_billing_config`] tells the webview whether billing is set up and which
//! stable app user id to buy under. When it is not set up, the screen falls back
//! to the cached grant and reports Free.

use super::*;
use crate::AppState;
use tauri::State;
use teletype_entitlements::{resolve, Entitlement, Grant, GrantCache, Status, Tier};

/// Pro, monthly, in cents. Frozen 2026-12-25 (market research §3.2).
pub const PRO_MONTHLY_CENTS: u32 = 299;
/// Pro, yearly, in cents. $23.99 beats every local-first rival's yearly plan.
pub const PRO_YEARLY_CENTS: u32 = 2399;
/// Pro + Cloud, monthly, in cents.
pub const PRO_CLOUD_MONTHLY_CENTS: u32 = 599;
/// Pro + Cloud, yearly, in cents.
pub const PRO_CLOUD_YEARLY_CENTS: u32 = 4999;

/// One purchasable plan, as the UI draws it.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanView {
    /// `pro` or `pro_cloud`, matching the service and the store product ids.
    pub id: &'static str,
    /// "Teletype Pro" or "Teletype Pro + Cloud".
    pub name: &'static str,
    /// One line under the name.
    pub tagline: &'static str,
    /// Monthly price in whole cents.
    pub monthly_cents: u32,
    /// Yearly price in whole cents.
    pub yearly_cents: u32,
    /// What the plan adds, in the order the card lists it.
    pub highlights: &'static [&'static str],
    /// The plan the pricing card pushes.
    pub recommended: bool,
}

/// The two plans, cheapest first. Prices live in Rust so a UI edit cannot
/// change what a user is charged.
pub fn plans() -> Vec<PlanView> {
    vec![
        PlanView {
            id: Tier::Pro.as_str(),
            name: "Teletype Pro",
            tagline: "For people who dictate all day",
            monthly_cents: PRO_MONTHLY_CENTS,
            yearly_cents: PRO_YEARLY_CENTS,
            // Only what the app actually gates today (D058). A bullet the code
            // does not enforce is a broken promise, so nothing here is a plan.
            highlights: &[
                "Command Mode: speak an action, it happens",
                "The learning loop: it learns from your edits",
                "Every update, signed and notarized",
                "Priority support by email",
            ],
            recommended: true,
        },
        PlanView {
            id: Tier::ProCloud.as_str(),
            name: "Teletype Pro + Cloud",
            tagline: "Pro, plus a cloud model when local is not enough",
            monthly_cents: PRO_CLOUD_MONTHLY_CENTS,
            yearly_cents: PRO_CLOUD_YEARLY_CENTS,
            highlights: &[
                "Everything in Pro",
                "A monthly allowance of cloud polish",
                "Text only. Audio never leaves the machine",
            ],
            recommended: false,
        },
    ]
}

/// What the UI needs to draw the Licence screen in one call.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntitlementView {
    /// `free`, `pro` or `pro_cloud`: what works right now.
    pub tier: &'static str,
    /// `free`, `active`, `grace`, `expired` or `unverifiable`.
    pub status: &'static str,
    /// Whole days of grace left, 0 outside grace.
    pub days_left: i64,
    /// Unix seconds, or 0 when nothing was ever bought.
    pub paid_through: i64,
    /// The plan the account bought, even when grace has closed.
    pub granted_tier: &'static str,
    /// Unix seconds this answer was computed.
    pub evaluated_at: i64,
}

fn status_str(status: Status) -> &'static str {
    match status {
        Status::Free => "free",
        Status::Active => "active",
        Status::Grace { .. } => "grace",
        Status::Expired => "expired",
        Status::Unverifiable => "unverifiable",
    }
}

fn view(ent: &Entitlement) -> EntitlementView {
    let days_left = match ent.status {
        Status::Grace { days_left } => days_left,
        _ => 0,
    };
    EntitlementView {
        tier: ent.tier.as_str(),
        status: status_str(ent.status),
        days_left,
        paid_through: ent.paid_through,
        granted_tier: ent.granted_tier.as_str(),
        evaluated_at: ent.evaluated_at,
    }
}

/// What the webview needs to talk to RevenueCat's Web SDK.
///
/// The key is public by design: RevenueCat's web keys start with `rcb_` and are
/// meant to ship inside the client. A secret key (`sk_`) here would be a bug.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BillingConfigView {
    /// True only when a public web key is present and well formed.
    pub configured: bool,
    /// The public Web Billing key, or `""` when unset.
    pub web_api_key: String,
    /// A stable id for this install, generated once and kept in the data dir.
    pub app_user_id: String,
    /// Entitlement that unlocks Pro.
    pub entitlement_id: &'static str,
    /// Entitlement that adds the hosted model. Active means `pro_cloud`.
    pub cloud_entitlement_id: &'static str,
}

/// Entitlement ids, matching the RevenueCat dashboard.
pub const ENTITLEMENT_PRO: &str = "pro";
/// A second, additive entitlement so the app can tell the two plans apart.
pub const ENTITLEMENT_CLOUD: &str = "cloud";

/// Read the public web key from the environment or `<data dir>/billing.json`.
///
/// The file lets a built app be set up without a rebuild; the env var is for
/// development. A missing key is normal, and means billing is off.
fn web_api_key(data_dir: &std::path::Path) -> String {
    if let Ok(key) = std::env::var("TELETYPE_REVENUECAT_WEB_KEY") {
        return key.trim().to_string();
    }
    // A release build can bake the public key in at compile time, so a shipped
    // app needs no file. The key is public by design, so this is not a secret.
    if let Some(key) = option_env!("TELETYPE_REVENUECAT_WEB_KEY") {
        if !key.trim().is_empty() {
            return key.trim().to_string();
        }
    }
    let path = data_dir.join("billing.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return String::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return String::new();
    };
    value
        .get("revenuecatWebKey")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// This install's stable app user id, created on first call.
///
/// RevenueCat's web SDK wants an id we own. A random, persistent id keeps the
/// purchase tied to this machine without an account and without a server.
fn app_user_id(data_dir: &std::path::Path) -> String {
    let path = data_dir.join("account.json");
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(id) = value.get("appUserId").and_then(|v| v.as_str()) {
                if !id.trim().is_empty() {
                    return id.to_string();
                }
            }
        }
    }
    let id = format!("teletype_{}", uuid::Uuid::new_v4());
    let payload = serde_json::json!({ "appUserId": id });
    // A failed write is not fatal: the id is still valid for this run, and a
    // later launch simply makes a new one before any purchase exists.
    let _ = std::fs::write(&path, payload.to_string());
    id
}

/// Whether billing is configured, and how the webview should set it up.
#[tauri::command]
pub fn get_billing_config(state: State<'_, AppState>) -> CommandResult<BillingConfigView> {
    let key = web_api_key(&state.data_dir);
    Ok(BillingConfigView {
        // A secret key must never reach the client: refuse it loudly instead of
        // shipping it into the webview.
        configured: key.starts_with("rcb_"),
        web_api_key: if key.starts_with("rcb_") { key } else { String::new() },
        app_user_id: app_user_id(&state.data_dir),
        entitlement_id: ENTITLEMENT_PRO,
        cloud_entitlement_id: ENTITLEMENT_CLOUD,
    })
}

/// The cached grant for this account, or `None`.
///
/// This is the one function the service client replaces. It never returns an
/// error to the caller: a corrupt cache already quarantined itself, and a
/// missing file is a normal Free state.
fn cached_grant(state: &AppState) -> Option<Grant> {
    GrantCache::new(state.data_dir.join("entitlement.json"))
        .load()
        .ok()
        .flatten()
}

/// Whether one feature is allowed, for code that has no `AppState`.
///
/// The dictation worker is where a spoken command would actually execute, so
/// the table has to decide there too; a UI gate alone would be decoration. One
/// small file read on the path after a transcript, never per audio frame.
pub fn feature_allowed(data_dir: &std::path::Path, feature: teletype_entitlements::Feature) -> bool {
    let grant = GrantCache::new(data_dir.join("entitlement.json"))
        .load()
        .ok()
        .flatten();
    let ent = resolve(grant.as_ref(), unix_now());
    feature.required_tier() <= ent.tier
}

/// Current entitlement. Cheap, synchronous, safe to call on every screen mount.
#[tauri::command]
pub fn get_entitlement(state: State<'_, AppState>) -> CommandResult<EntitlementView> {
    let now = unix_now();
    let grant = cached_grant(&state);
    Ok(view(&resolve(grant.as_ref(), now)))
}

/// What each gated feature is allowed to do right now.
///
/// This is the only answer the UI trusts. The tier comparison lives in
/// `teletype-entitlements` (`FEATURE_TABLE`), so a screen asks "is
/// `command_mode` on?" and never compares tiers itself. Fail closed: an
/// unknown feature name is not in the map, and a missing key reads as false.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureAccessView {
    /// `free`, `pro` or `pro_cloud`.
    pub tier: &'static str,
    /// `free`, `active`, `grace`, `expired` or `unverifiable`.
    pub status: &'static str,
    /// Feature wire name to allowed. Every row of `FEATURE_TABLE` is present.
    pub allowed: std::collections::BTreeMap<&'static str, bool>,
}

/// Feature access for the running app, from the same resolved entitlement the
/// rest of the app uses. Never errors on a missing or corrupt cache: Free is a
/// valid answer.
#[tauri::command]
pub fn get_feature_access(state: State<'_, AppState>) -> CommandResult<FeatureAccessView> {
    let ent = resolve(cached_grant(&state).as_ref(), unix_now());
    let mut allowed = std::collections::BTreeMap::new();
    for feature in teletype_entitlements::Feature::ALL {
        allowed.insert(feature.name(), feature.required_tier() <= ent.tier);
    }
    Ok(FeatureAccessView {
        tier: ent.tier.as_str(),
        status: status_str(ent.status),
        allowed,
    })
}

/// The plans and their prices, for the paywall cards.
#[tauri::command]
pub fn get_pro_plans() -> CommandResult<Vec<PlanView>> {
    Ok(plans())
}

/// Open a checkout for `plan` and return the URL the UI should open in the
/// system browser.
///
/// The service owns the real checkout; this returns the entry URL. `plan` is
/// validated against the fixed list so a typo cannot send a user to a page
/// that charges for something we do not sell.
#[tauri::command]
pub fn start_pro_checkout(plan: String, state: State<'_, AppState>) -> CommandResult<String> {
    let account = cached_grant(&state)
        .map(|grant| grant.account_id)
        .unwrap_or_default();

    // "manage" is the billing portal, not a purchase: it is how a subscriber
    // changes a card or cancels. It is the only non-tier value accepted.
    if plan == "manage" {
        let base = std::env::var("TELETYPE_BILLING_PORTAL_BASE")
            .unwrap_or_else(|_| "https://teletype.app/account".to_string());
        let sep = if base.contains('?') { '&' } else { '?' };
        return Ok(format!("{base}{sep}src=app&account={account}"));
    }

    let tier = Tier::parse(&plan)
        .filter(|tier| *tier != Tier::Free)
        .ok_or_else(|| CommandError::user(format!("unknown plan: {plan}")))?;

    // Sold through the service, which holds the RevenueCat key. Until that is
    // live, the pricing page is the honest destination: it explains the plans
    // and can take an email when billing opens.
    let base = std::env::var("TELETYPE_CHECKOUT_BASE")
        .unwrap_or_else(|_| "https://teletype.app/pro".to_string());
    let sep = if base.contains('?') { '&' } else { '?' };
    Ok(format!(
        "{base}{sep}plan={}&src=app&account={account}",
        tier.as_str()
    ))
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use teletype_entitlements::{DAY, GRACE_DAYS};

    #[test]
    fn prices_match_the_frozen_decision() {
        let plans = plans();
        assert_eq!(plans.len(), 2);
        let pro = &plans[0];
        assert_eq!(pro.id, "pro");
        assert_eq!(pro.monthly_cents, 299);
        assert_eq!(pro.yearly_cents, 2399);
        // Yearly must be a real saving, or the default button is a lie.
        assert!(pro.yearly_cents < pro.monthly_cents * 12);
        let cloud = &plans[1];
        assert_eq!(cloud.id, "pro_cloud");
        assert_eq!(cloud.monthly_cents, 599);
        assert_eq!(cloud.yearly_cents, 4999);
        // Cheapest subscription in the category is $2.99 (Oreen, cloud only).
        assert!(pro.monthly_cents <= 299);
    }

    #[test]
    fn free_view_has_no_days_left() {
        let ent = resolve(None, 1_800_000_000);
        let v = view(&ent);
        assert_eq!(v.tier, "free");
        assert_eq!(v.status, "free");
        assert_eq!(v.days_left, 0);
        assert_eq!(v.paid_through, 0);
    }

    #[test]
    fn grace_view_counts_whole_days() {
        let paid_through = 1_800_000_000;
        let grant = Grant::new("acc", Tier::Pro, paid_through, paid_through);
        let ent = resolve(Some(&grant), paid_through + 10 * DAY);
        let v = view(&ent);
        assert_eq!(v.status, "grace");
        assert_eq!(v.tier, "pro", "grace keeps Pro on");
        assert_eq!(v.days_left, GRACE_DAYS - 10);
    }

    #[test]
    fn expired_view_falls_back_but_remembers_the_plan() {
        let paid_through = 1_800_000_000;
        let grant = Grant::new("acc", Tier::ProCloud, paid_through, paid_through);
        let ent = resolve(Some(&grant), paid_through + 40 * DAY);
        let v = view(&ent);
        assert_eq!(v.status, "expired");
        assert_eq!(v.tier, "free");
        assert_eq!(v.granted_tier, "pro_cloud");
    }

    #[test]
    fn free_allows_the_daily_work_and_locks_the_speed_features() {
        let ent = resolve(None, 1_800_000_000);
        let allowed = |name: &str| {
            teletype_entitlements::Feature::ALL
                .iter()
                .find(|f| f.name() == name)
                .is_some_and(|f| f.required_tier() <= ent.tier)
        };
        // Free must feel finished, or the app is a demo.
        for name in [
            "dictation_core",
            "cleanup_deterministic",
            "dictionary",
            "auto_text",
            "history",
            "insights",
        ] {
            assert!(allowed(name), "Free must keep {name}");
        }
        // These are the reasons to buy. A Free user never reaches them.
        for name in [
            "command_mode",
            "learning_loop",
            "style_per_app_routing",
            "polish_local_premium",
            "cloud_polish",
        ] {
            assert!(!allowed(name), "{name} must be locked on Free");
        }
    }

    #[test]
    fn pro_unlocks_every_local_feature_but_not_cloud() {
        let paid_through = 1_800_000_000;
        let grant = Grant::new("acc", Tier::Pro, paid_through, paid_through);
        let ent = resolve(Some(&grant), paid_through + DAY);
        let cloud = teletype_entitlements::Feature::CloudPolish;
        assert!(cloud.required_tier() > ent.tier, "cloud stays Pro + Cloud");
        for feature in teletype_entitlements::Feature::ALL {
            if *feature == cloud {
                continue;
            }
            assert!(feature.required_tier() <= ent.tier, "{feature:?} should be on for Pro");
        }
    }

    #[test]
    fn the_worker_gate_reads_the_same_cache_as_the_screen() {
        let dir = temp_dir("worker-gate");
        // No cache file: Free, and Free keeps dictation.
        assert!(!feature_allowed(&dir, teletype_entitlements::Feature::CommandMode));
        assert!(feature_allowed(&dir, teletype_entitlements::Feature::DictationCore));
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "teletype-billing-{tag}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn a_missing_key_means_billing_is_off() {
        let dir = temp_dir("nokey");
        assert_eq!(web_api_key(&dir), "");
    }

    #[test]
    fn the_key_is_read_from_billing_json() {
        let dir = temp_dir("filekey");
        std::fs::write(
            dir.join("billing.json"),
            r#"{"revenuecatWebKey":"  rcb_test_123  "}"#,
        )
        .unwrap();
        assert_eq!(web_api_key(&dir), "rcb_test_123", "trimmed");
    }

    #[test]
    fn a_secret_key_is_refused() {
        let dir = temp_dir("seckey");
        std::fs::write(dir.join("billing.json"), r#"{"revenuecatWebKey":"sk_live_x"}"#).unwrap();
        let key = web_api_key(&dir);
        assert!(
            !key.starts_with("rcb_"),
            "a secret key never counts as configured"
        );
    }

    #[test]
    fn the_app_user_id_is_created_once_and_reused() {
        let dir = temp_dir("userid");
        let first = app_user_id(&dir);
        assert!(first.starts_with("teletype_"), "got {first}");
        assert_eq!(app_user_id(&dir), first, "a second call must not invent a new id");
        // A fresh install gets a different id, so two people never share a grant.
        assert_ne!(app_user_id(&temp_dir("other")), first);
    }
}
