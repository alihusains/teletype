//! Teletype Pro entitlements: the tier table, the subscription grant, and the
//! offline grace window.
//!
//! The product is sold as a subscription, so entitlement belongs to an
//! **account**, not a licence key. This crate holds the rules. It does not do
//! networking, does not read audio or text, and is not on the paste path.
//!
//! Law of the land:
//! - Free is real: dictation, cleanup, dictionary, AutoText, history, insights
//!   and the small local polish model never ask anyone to pay.
//! - A gate hides a feature. It never breaks a take, never blocks a paste, and
//!   never loses text.
//! - Price decision 2026-12-25: Pro $2.99/mo or $23.99/yr, Pro + Cloud
//!   $5.99/mo or $49.99/yr. No lifetime plan. See
//!   `docs/plans/2026-12-25-market-research.md` §3.2.

#![forbid(unsafe_code)]

mod grant;
mod source;
mod tier;

pub use grant::{resolve, Entitlement, Grant, Status, CLOCK_SKEW_SECS, DAY, GRACE_DAYS};
pub use source::{CacheError, GrantCache, GrantSource, MockSource};
pub use tier::{Feature, Tier, FEATURE_TABLE};

/// The whole table as JSON, for the UI. The React side never hard-codes a tier.
pub fn feature_table_json() -> String {
    let rows: Vec<(Feature, &'static str)> = FEATURE_TABLE
        .iter()
        .map(|(feature, tier)| (*feature, tier.as_str()))
        .collect();
    serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNT: &str = "3f2a1c9e-0000-4000-8000-000000000001";
    const T0: i64 = 1_800_000_000;

    fn grant(tier: Tier, paid_through: i64) -> Grant {
        Grant::new(ACCOUNT, tier, T0, paid_through)
    }

    #[test]
    fn feature_table_covers_every_feature() {
        for feature in Feature::ALL {
            assert!(
                FEATURE_TABLE.iter().any(|(f, _)| f == feature),
                "{feature:?} has no row in FEATURE_TABLE; decide its tier"
            );
        }
        assert_eq!(Feature::ALL.len(), FEATURE_TABLE.len());
    }

    #[test]
    fn every_feature_has_a_unique_wire_name() {
        let mut names: Vec<&str> = Feature::ALL.iter().map(|f| f.name()).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(names.len(), before, "two features share a wire name");
        assert!(names.iter().all(|n| !n.is_empty() && n.is_ascii()));
    }

    #[test]
    fn free_never_pays_for_the_core() {
        let now = T0;
        let ent = resolve(None, now);
        assert_eq!(ent.tier, Tier::Free);
        assert_eq!(ent.status, Status::Free);
        for feature in [
            Feature::DictationCore,
            Feature::CleanupDeterministic,
            Feature::Dictionary,
            Feature::AutoText,
            Feature::History,
            Feature::Insights,
            Feature::LearningManual,
            Feature::FileTranscriptionSingle,
            Feature::PolishLocalBasic,
        ] {
            assert!(ent.allows(feature), "Free must allow {feature:?}");
        }
        for feature in [
            Feature::CommandMode,
            Feature::CloudPolish,
            Feature::StylePerAppRouting,
        ] {
            assert!(!ent.allows(feature), "Free must not allow {feature:?}");
        }
    }

    #[test]
    fn pro_allows_advanced_work_but_not_cloud() {
        let ent = resolve(Some(&grant(Tier::Pro, T0 + 30 * DAY)), T0 + DAY);
        assert_eq!(ent.tier, Tier::Pro);
        assert!(ent.allows(Feature::CommandMode));
        assert!(ent.allows(Feature::LearningLoop));
        assert!(ent.allows(Feature::FileTranscriptionBatch));
        assert!(ent.allows(Feature::SupportPriority));
        assert!(!ent.allows(Feature::CloudPolish));
    }

    #[test]
    fn pro_cloud_includes_pro() {
        let ent = resolve(Some(&grant(Tier::ProCloud, T0 + 30 * DAY)), T0 + DAY);
        assert_eq!(ent.tier, Tier::ProCloud);
        assert!(ent.allows(Feature::CloudPolish));
        assert!(ent.allows(Feature::CommandMode));
        assert!(ent.allows(Feature::DictationCore));
    }

    #[test]
    fn grace_runs_for_fourteen_days_then_stops() {
        let paid_through = T0 + 30 * DAY;

        // Day 1 after payday is active, not grace.
        assert_eq!(
            resolve(Some(&grant(Tier::Pro, paid_through)), paid_through).status,
            Status::Active
        );

        // Day 13: grace, two days left (13 done, 14th partly left).
        let day_13 = resolve(
            Some(&grant(Tier::Pro, paid_through)),
            paid_through + 13 * DAY,
        );
        assert_eq!(day_13.status, Status::Grace { days_left: 1 });
        assert_eq!(day_13.tier, Tier::Pro, "grace keeps Pro working");

        // One second before the window closes, Pro still works.
        let just_inside = paid_through + GRACE_DAYS * DAY - 1;
        assert!(matches!(
            resolve(Some(&grant(Tier::Pro, paid_through)), just_inside).status,
            Status::Grace { .. }
        ));

        // The exact boundary is Expired: grace is not open ended.
        let boundary = resolve(
            Some(&grant(Tier::Pro, paid_through)),
            paid_through + GRACE_DAYS * DAY,
        );
        assert_eq!(boundary.status, Status::Expired);
        assert_eq!(boundary.tier, Tier::Free);
        assert_eq!(boundary.granted_tier, Tier::Pro);

        // Day 15 is Expired, and Free features still work.
        let day_15 = resolve(
            Some(&grant(Tier::Pro, paid_through)),
            paid_through + 15 * DAY,
        );
        assert_eq!(day_15.status, Status::Expired);
        assert!(day_15.allows(Feature::DictationCore));
        assert!(!day_15.allows(Feature::CommandMode));
    }

    #[test]
    fn a_clock_that_went_backwards_never_crashes_or_locks_the_app() {
        let g = grant(Tier::Pro, T0 + 30 * DAY);
        let ent = resolve(Some(&g), T0 - 365 * DAY);
        assert_eq!(ent.status, Status::Unverifiable);
        assert_eq!(ent.tier, Tier::Free);
        assert!(
            ent.allows(Feature::DictationCore),
            "a bad clock must not stop dictation"
        );
    }

    #[test]
    fn small_clock_skew_is_tolerated() {
        let g = grant(Tier::Pro, T0 + 30 * DAY);
        let ent = resolve(Some(&g), T0 - CLOCK_SKEW_SECS);
        assert_eq!(ent.status, Status::Active);
        assert_eq!(ent.tier, Tier::Pro);
    }

    #[test]
    fn unknown_tier_strings_do_not_silently_grants_free() {
        assert_eq!(Tier::parse("PRO"), Some(Tier::Pro));
        assert_eq!(Tier::parse(" pro_cloud "), Some(Tier::ProCloud));
        assert_eq!(Tier::parse("pro-lifetime"), None);
        assert_eq!(Tier::parse(""), None);
    }

    #[test]
    fn mock_source_answers_without_network() {
        let free = MockSource::free();
        assert!(free.current().unwrap().is_none());
        let pro = MockSource::with(grant(Tier::Pro, T0 + DAY));
        assert_eq!(pro.current().unwrap().unwrap().tier, Tier::Pro);
    }

    #[test]
    fn cache_round_trips_and_quarantines_a_corrupt_file() {
        let dir = std::env::temp_dir().join(format!("teletype-ent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = GrantCache::new(dir.join("entitlement.json"));

        // Missing file is "no account", not an error.
        assert!(cache.load().unwrap().is_none());

        let g = grant(Tier::Pro, T0 + 30 * DAY);
        cache.save(&g).unwrap();
        assert_eq!(cache.load().unwrap(), Some(g.clone()));

        // Corrupt it, then expect quarantine plus a clean Free answer.
        std::fs::write(cache.path(), b"{not json").unwrap();
        let err = cache.load().unwrap_err();
        assert!(matches!(err, CacheError::Corrupt(_)));
        assert!(dir.join("entitlement.corrupt").exists());
        assert!(cache.load().unwrap().is_none(), "quarantined file is gone");

        // Sign-out clears it, and clearing twice is fine.
        cache.save(&g).unwrap();
        cache.clear().unwrap();
        cache.clear().unwrap();
        assert!(cache.load().unwrap().is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn table_json_names_every_feature() {
        let json = feature_table_json();
        for feature in Feature::ALL {
            let needle = format!("{feature:?}");
            let snake = to_snake(&needle);
            assert!(json.contains(&snake), "table json is missing {snake}");
        }
    }

    fn to_snake(name: &str) -> String {
        let mut out = String::new();
        for (i, ch) in name.chars().enumerate() {
            if ch.is_uppercase() {
                if i != 0 {
                    out.push('_');
                }
                out.extend(ch.to_lowercase());
            } else {
                out.push(ch);
            }
        }
        out
    }
}
