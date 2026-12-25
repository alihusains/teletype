//! Teletype Pro commands: the Licence screen's whole backend.
//!
//! Three rules live here, and nowhere else:
//! - Free features never ask for money. The screens call `get_entitlement` and
//!   draw from the answer; nothing on the dictation path calls this module.
//! - A gate hides a control. It never breaks a take, never blocks a paste and
//!   never loses text.
//! - No secret in the binary. The app asks the Teletype service with the
//!   account's session token; the RevenueCat secret key stays on the service.
//!
//! Until the service exists, this reads the cached grant and reports Free. The
//! shape is final so the service client is a drop-in: replace [`crate::commands::entitlements::cached_grant`]
//! with a fetch, keep everything else.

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
            tagline: "Everything that is not dictation",
            monthly_cents: PRO_MONTHLY_CENTS,
            yearly_cents: PRO_YEARLY_CENTS,
            highlights: &[
                "Signed, notarized builds and in-app updates",
                "Premium local polish models, chosen per app",
                "Per-app style routing",
                "The automatic learning loop",
                "Command Mode: speak an action",
                "Batch file transcription",
                "Priority support",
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

/// Current entitlement. Cheap, synchronous, safe to call on every screen mount.
#[tauri::command]
pub fn get_entitlement(state: State<'_, AppState>) -> CommandResult<EntitlementView> {
    let now = unix_now();
    let grant = cached_grant(&state);
    Ok(view(&resolve(grant.as_ref(), now)))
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
}
