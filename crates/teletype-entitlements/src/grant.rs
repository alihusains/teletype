//! The signed subscription grant, and how long it still counts.
//!
//! The grant is issued by the Teletype service (which holds the RevenueCat
//! secret key), never by the app. It names an opaque account id, a tier and a
//! paid-through date. The app caches the last grant so a flight with no network
//! does not turn Pro off.

use serde::{Deserialize, Serialize};

use crate::tier::Tier;

/// Days Pro keeps working with no network. Fourteen is enough for a trip and
/// short enough that a cancelled subscription stops paying for itself quickly.
pub const GRACE_DAYS: i64 = 14;

/// Seconds in a day.
pub const DAY: i64 = 86_400;

/// How far the device clock may lead the grant's issue time before the grant is
/// treated as suspect. A minute covers normal clock drift.
pub const CLOCK_SKEW_SECS: i64 = 60;

/// A subscription grant as the service issues it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    /// Opaque account id. Not an email, not a device id, not a hostname.
    pub account_id: String,
    /// What is paid for.
    pub tier: Tier,
    /// Unix seconds when the service signed this grant.
    pub issued_at: i64,
    /// Unix seconds the subscription is paid through.
    pub paid_through: i64,
}

impl Grant {
    /// A grant for `tier`, paid through `paid_through`, issued now.
    pub fn new(
        account_id: impl Into<String>,
        tier: Tier,
        issued_at: i64,
        paid_through: i64,
    ) -> Self {
        Self {
            account_id: account_id.into(),
            tier,
            issued_at,
            paid_through,
        }
    }

    /// Unix seconds at which the grace window closes.
    pub fn grace_ends_at(&self) -> i64 {
        self.paid_through + GRACE_DAYS * DAY
    }

    /// The device clock is earlier than the grant's issue time, so the grant
    /// cannot be trusted. Weaker than "expired": the app must not punish the
    /// user for a clock, only fall back to Free.
    pub fn clock_is_suspect(&self, now: i64) -> bool {
        now + CLOCK_SKEW_SECS < self.issued_at
    }
}

/// Why an entitlement is not fully active. Every variant is a sentence the
/// Licence screen can show, and none of them stops the app working.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// No grant at all: first run, or signed out.
    Free,
    /// Paid through today.
    Active,
    /// Past the paid-through date but inside the grace window.
    Grace { days_left: i64 },
    /// Past the grace window.
    Expired,
    /// The cached grant is corrupt, or the clock went backwards.
    Unverifiable,
}

/// The answer the app draws from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entitlement {
    /// The tier the user may use **right now**, after grace is applied.
    pub tier: Tier,
    /// The tier that was bought, even when grace has closed.
    pub granted_tier: Tier,
    /// Paid-through date, or 0 with no grant.
    pub paid_through: i64,
    /// When this answer was computed.
    pub evaluated_at: i64,
    /// What the Licence screen should say.
    pub status: Status,
}

impl Entitlement {
    /// No account, or nothing bought. Free forever.
    pub fn free(now: i64) -> Self {
        Self {
            tier: Tier::Free,
            granted_tier: Tier::Free,
            paid_through: 0,
            evaluated_at: now,
            status: Status::Free,
        }
    }

    /// Is `feature` allowed right now?
    ///
    /// This is the only question the rest of the app asks. A `false` hides a
    /// control; it must never interrupt dictation or a paste.
    pub fn allows(&self, feature: crate::tier::Feature) -> bool {
        self.tier >= feature.required_tier()
    }
}

/// Turn a cached grant into an entitlement at time `now`.
///
/// Rules, in order:
/// 1. No grant: Free.
/// 2. Clock earlier than the grant: `Unverifiable`, Free. The grant is kept, so
///    the user is not downgraded permanently by a wrong clock.
/// 3. `now <= paid_through`: `Active` at the granted tier.
/// 4. `now < grace_ends_at`: `Grace` at the granted tier, with whole days left.
/// 5. Otherwise: `Expired` at Free, so a cancelled subscription stops working.
pub fn resolve(grant: Option<&Grant>, now: i64) -> Entitlement {
    let Some(grant) = grant else {
        return Entitlement::free(now);
    };

    if grant.clock_is_suspect(now) {
        return Entitlement {
            tier: Tier::Free,
            granted_tier: grant.tier,
            paid_through: grant.paid_through,
            evaluated_at: now,
            status: Status::Unverifiable,
        };
    }

    if now <= grant.paid_through {
        return Entitlement {
            tier: grant.tier,
            granted_tier: grant.tier,
            paid_through: grant.paid_through,
            evaluated_at: now,
            status: Status::Active,
        };
    }

    if now < grant.grace_ends_at() {
        // Whole days remaining, rounded up, so "1 day left" appears all day.
        let secs_left = grant.grace_ends_at() - now;
        return Entitlement {
            tier: grant.tier,
            granted_tier: grant.tier,
            paid_through: grant.paid_through,
            evaluated_at: now,
            status: Status::Grace {
                days_left: (secs_left + DAY - 1) / DAY,
            },
        };
    }

    Entitlement {
        tier: Tier::Free,
        granted_tier: grant.tier,
        paid_through: grant.paid_through,
        evaluated_at: now,
        status: Status::Expired,
    }
}
