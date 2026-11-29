// SPDX-License-Identifier: GPL-3.0-only

use std::io;

use super::account::MergeError;
use super::award::{Context, prerelease};
use super::card::Date;
use super::*;

const ALPHA: Context = Context {
    app_version: "0.1.0-alpha.2",
    now: 1_800_000_000,
};
const STABLE: Context = Context {
    app_version: "1.0.0",
    now: 1_800_000_000,
};

fn passport(created: u64) -> Passport {
    Passport::new(PassportId::generate(), created, "0.1.0-alpha.2")
}

fn entitlement() -> Entitlement {
    Entitlement {
        key_id: "key-1".into(),
        payload: "secret-payload".into(),
        signature: "secret-signature".into(),
    }
}

fn granted(passport: &mut Passport, id: &str, at: u64) {
    assert_eq!(
        passport.award(id, AwardSource::Account, Some(entitlement()), at),
        Ok(true)
    );
}

#[test]
fn a_new_passport_is_anonymous_and_versioned() {
    let passport = passport(100);
    assert_eq!(passport.display_name(), DEFAULT_NAME);
    assert!(!passport.has_name());
    assert_eq!(passport.created().at, 100);
    assert_eq!(passport.created().source, OriginSource::Local);
    assert_eq!(passport.modified(), 100);
    assert!(passport.stamps().is_empty());
    assert!(passport.account().is_none());
    assert!(passport.encode().contains("\"version\": 1"));
}

#[test]
fn identifiers_are_random_canonical_uuids() {
    let first = PassportId::generate();
    let second = PassportId::generate();
    assert_ne!(first, second);
    for id in [&first, &second] {
        assert_eq!(PassportId::parse(id.as_str()).as_ref(), Some(id));
        assert_eq!(&id.as_str()[14..15], "4", "version 4");
        assert!(matches!(&id.as_str()[19..20], "8" | "9" | "a" | "b"));
    }
    assert!(PassportId::parse("not-a-uuid").is_none());
    assert!(PassportId::parse("6F9619FF-8B86-D011-B42D-00C04FC964FF").is_none());
}

#[test]
fn a_passport_survives_a_round_trip_through_its_file() {
    let directory = std::env::temp_dir().join(format!("elaris-passport-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("passport.json");
    assert_eq!(Passport::load(&path).unwrap(), None);

    let mut original = passport(100);
    original.set_display_name("Ada Lovelace", 200);
    original.set_appearance(
        Appearance {
            palette: Palette::Dusk,
            artwork: Artwork::Orbit,
        },
        300,
    );
    original.award_eligible(&ALPHA);
    std::fs::write(&path, original.encode()).unwrap();

    let restored = Passport::load(&path).unwrap().unwrap();
    assert_eq!(restored, original);
    assert_eq!(restored.id(), original.id());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn names_are_cleaned_and_empty_names_restore_the_default() {
    let mut passport = passport(1);
    assert!(passport.set_display_name("  Ada \t\n  Lovelace  ", 2));
    assert_eq!(passport.display_name(), "Ada Lovelace");
    assert_eq!(passport.modified(), 2);
    assert!(!passport.set_display_name("Ada Lovelace", 3), "unchanged");
    assert_eq!(passport.modified(), 2);

    let long = "Wolfeschlegelsteinhausenbergerdorff the Elder";
    passport.set_display_name(long, 4);
    assert_eq!(passport.display_name().chars().count(), NAME_LIMIT);
    passport.set_display_name("名前がとても長いユーザー🙂", 5);
    assert_eq!(passport.display_name(), "名前がとても長いユーザー🙂");

    assert!(passport.set_display_name("   ", 6));
    assert_eq!(passport.display_name(), DEFAULT_NAME);
    assert!(!passport.has_name());
}

#[test]
fn appearance_changes_are_recorded() {
    let mut passport = passport(1);
    let appearance = Appearance {
        palette: Palette::Ember,
        artwork: Artwork::Horizon,
    };
    assert!(passport.set_appearance(appearance, 9));
    assert_eq!(passport.appearance(), appearance);
    assert_eq!(passport.modified(), 9);
    assert!(!passport.set_appearance(appearance, 10));
    assert_eq!(passport.card().appearance, appearance);
}

#[test]
fn awarding_is_idempotent() {
    let mut passport = passport(1);
    assert_eq!(passport.award_eligible(&ALPHA), ["first-light"]);
    assert!(passport.award_eligible(&ALPHA).is_empty());
    assert_eq!(
        passport.award("first-light", AwardSource::Local, None, 99),
        Ok(false)
    );
    assert_eq!(passport.stamps().len(), 1);
    assert_eq!(passport.stamps()[0].awarded, ALPHA.now);
    assert_eq!(passport.stamps()[0].source, AwardSource::Local);
}

#[test]
fn only_alpha_builds_earn_first_light() {
    for (version, earns) in [
        ("0.1.0-alpha.2", true),
        ("0.1.0-alpha", true),
        ("0.2.0-beta.1", false),
        ("1.0.0", false),
        ("1.0.0+alpha", false),
    ] {
        let mut passport = passport(1);
        let context = Context {
            app_version: version,
            now: 5,
        };
        assert_eq!(
            !passport.award_eligible(&context).is_empty(),
            earns,
            "{version}"
        );
    }
}

#[test]
fn restricted_stamps_are_never_awarded_locally() {
    for id in ["founding-100", "early-supporter", "contributor"] {
        let definition = stamps::find(id).unwrap();
        // No installation date, version or clock makes these locally eligible.
        for context in [
            ALPHA,
            STABLE,
            Context {
                app_version: "0.0.1-alpha",
                now: 0,
            },
        ] {
            assert!(!definition.locally_eligible(&context), "{id}");
        }
        let mut passport = passport(0);
        assert_eq!(
            passport.award(id, AwardSource::Local, None, 1),
            Err(AwardError::Unverified)
        );
        assert_eq!(
            passport.award(id, AwardSource::Local, Some(entitlement()), 1),
            Err(AwardError::Unverified)
        );
        assert_eq!(
            passport.award(id, AwardSource::Account, None, 1),
            Err(AwardError::Unverified)
        );
        assert!(!passport.has_stamp(id));
    }
    assert_eq!(
        passport(0).award("made-up", AwardSource::Local, None, 1),
        Err(AwardError::Unknown)
    );
}

#[test]
fn release_stamps_stay_inactive_until_their_dates_are_set() {
    for id in ["first-orbit", "anniversary-1"] {
        let definition = stamps::find(id).unwrap();
        assert_eq!(definition.window, None, "{id} must not be configured yet");
        for now in [0, ALPHA.now, u64::MAX] {
            assert!(!definition.locally_eligible(&Context { now, ..STABLE }));
        }
    }
}

#[test]
fn a_hand_edited_restricted_stamp_earns_no_designation() {
    let mut text: serde_json::Value = serde_json::from_str(&passport(1).encode()).unwrap();
    text["stamps"] = serde_json::json!([
        { "id": "founding-100", "awarded": 1, "source": "local" }
    ]);
    let forged = Passport::decode(&text.to_string()).unwrap();
    assert_eq!(forged.card().designation, "Member");

    let mut verified = passport(1);
    granted(&mut verified, "founding-100", 2);
    granted(&mut verified, "early-supporter", 2);
    assert_eq!(verified.card().designation, "Founding member");
}

#[test]
fn duplicate_stamps_in_a_file_keep_the_earliest_award() {
    let mut text: serde_json::Value = serde_json::from_str(&passport(1).encode()).unwrap();
    text["stamps"] = serde_json::json!([
        { "id": "first-light", "awarded": 30, "source": "local" },
        { "id": "first-light", "awarded": 10, "source": "local" },
        { "id": "first-light", "awarded": 20, "source": "local" },
    ]);
    let passport = Passport::decode(&text.to_string()).unwrap();
    assert_eq!(passport.stamps().len(), 1);
    assert_eq!(passport.stamps()[0].awarded, 10);
}

#[test]
fn newer_and_unversioned_formats_are_refused() {
    let mut text: serde_json::Value = serde_json::from_str(&passport(1).encode()).unwrap();
    text["version"] = (SCHEMA_VERSION + 1).into();
    let error = Passport::decode(&text.to_string()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Unsupported);

    text.as_object_mut().unwrap().remove("version");
    let error = Passport::decode(&text.to_string()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn optional_fields_default_and_unknown_stamps_are_kept() {
    let id = PassportId::generate();
    let minimal = format!(
        r#"{{"version":1,"id":"{}","created":{{"at":5,"source":"local","app_version":"0.1.0-alpha.2"}},"modified":5,
        "stamps":[{{"id":"from-the-future","awarded":6,"source":"local"}}]}}"#,
        id.as_str()
    );
    let passport = Passport::decode(&minimal).unwrap();
    assert_eq!(passport.appearance(), Appearance::default());
    assert_eq!(passport.display_name(), DEFAULT_NAME);
    assert!(
        passport.has_stamp("from-the-future"),
        "kept for a newer Elaris"
    );
    assert!(passport.card().stamps.is_empty(), "but not drawn");
    assert!(
        Passport::decode(&passport.encode())
            .unwrap()
            .has_stamp("from-the-future")
    );
}

#[test]
fn corrupted_files_are_errors_not_panics() {
    for text in [
        "",
        "{",
        "null",
        "[]",
        r#"{"version":1}"#,
        r#"{"version":1,"id":"nope","created":{"at":1,"source":"local","app_version":""},"modified":1}"#,
        "\u{0}\u{1}garbage",
    ] {
        let error = Passport::decode(text).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{text:?}");
    }
}

#[test]
fn the_card_carries_nothing_private() {
    let mut passport = passport(1_780_000_000);
    passport.set_display_name("Ada", 2);
    passport.award_eligible(&ALPHA);
    granted(&mut passport, "early-supporter", 3);
    passport.link_account("account-123", 4).unwrap();

    let card = passport.card();
    let shown = format!("{card:?}");
    for secret in [
        passport.id().as_str(),
        "account-123",
        "secret-payload",
        "secret-signature",
        "key-1",
    ] {
        assert!(!shown.contains(secret), "the card leaks {secret}");
    }
    assert_eq!(card.name, "Ada");
    assert_eq!(card.designation, "Early supporter");
    assert_eq!(card.edition, "ALPHA");
    assert_eq!(card.joined.year, 2026);
    let ids: Vec<&str> = card
        .stamps
        .iter()
        .map(|stamp| stamp.definition.id)
        .collect();
    assert_eq!(ids, ["early-supporter", "first-light"]);
}

#[test]
fn the_compact_card_features_a_few_stamps() {
    let mut passport = passport(1);
    for id in ["founding-100", "early-supporter", "contributor"] {
        granted(&mut passport, id, 2);
    }
    passport.award_eligible(&ALPHA);
    let card = passport.card();
    assert_eq!(card.featured().len(), card::CARD_STAMPS);
    assert_eq!(card.more(), 1);
}

#[test]
fn prerelease_tags_and_dates() {
    assert_eq!(prerelease("0.1.0-alpha.2"), Some("alpha"));
    assert_eq!(prerelease("2.0.0-rc.1+build"), Some("rc"));
    assert_eq!(prerelease("1.0.0"), None);
    assert_eq!(
        Date::from_unix(0),
        Date {
            year: 1970,
            month: 1,
            day: 1
        }
    );
    assert_eq!(Date::from_unix(1_795_910_400).long(), "29 November 2026");
    assert_eq!(Date::from_unix(951_782_400).long(), "29 February 2000");
}

#[test]
fn linking_keeps_the_identifier_and_creation_record() {
    let mut passport = passport(7);
    let (id, created) = (passport.id().clone(), passport.created().clone());
    assert_eq!(passport.link_account("account-a", 50), Ok(true));
    assert_eq!(passport.link_account("account-a", 60), Ok(false));
    assert_eq!(
        passport.link_account("account-b", 70),
        Err(MergeError::DifferentAccounts)
    );
    assert_eq!(passport.id(), &id);
    assert_eq!(passport.created(), &created);
    assert_eq!(passport.account().unwrap().linked_at, 50);
}

#[test]
fn merging_keeps_the_original_identity_and_the_latest_customisation() {
    let mut laptop = passport(100);
    laptop.set_display_name("Laptop name", 500);
    let mut desktop = passport(50);
    desktop.set_display_name("Desktop name", 400);
    desktop.set_appearance(
        Appearance {
            palette: Palette::Glacier,
            artwork: Artwork::Arch,
        },
        450,
    );

    let mut merged = laptop.clone();
    merged.merge(&desktop, |_| true).unwrap();
    assert_eq!(
        merged.id(),
        desktop.id(),
        "the older Passport is the original"
    );
    assert_eq!(merged.created(), desktop.created());
    assert_eq!(merged.display_name(), "Laptop name", "changed last");
    assert_eq!(merged.appearance(), Appearance::default());
    assert_eq!(merged.modified(), 500);

    let mut reversed = desktop.clone();
    reversed.merge(&laptop, |_| true).unwrap();
    assert_eq!(reversed, merged, "merging is symmetric");

    let mut again = merged.clone();
    again.merge(&desktop, |_| true).unwrap();
    again.merge(&laptop, |_| true).unwrap();
    assert_eq!(again, merged, "merging is idempotent");
}

#[test]
fn merging_unites_stamps_without_duplicates_and_checks_entitlements() {
    let mut local = passport(1);
    local.award_eligible(&ALPHA);
    let mut account = passport(1);
    account.award_eligible(&Context { now: 10, ..ALPHA });
    account.link_account("account-a", 20).unwrap();
    granted(&mut account, "early-supporter", 30);
    granted(&mut account, "founding-100", 31);

    let mut merged = local.clone();
    merged
        .merge(&account, |stamp| stamp.id != "founding-100")
        .unwrap();
    let ids: Vec<&str> = merged
        .stamps()
        .iter()
        .map(|stamp| stamp.id.as_str())
        .collect();
    assert_eq!(ids, ["first-light", "early-supporter"]);
    assert_eq!(merged.stamps()[0].awarded, ALPHA.now.min(10));
    assert_eq!(merged.account().unwrap().account_id, "account-a");

    // An entitlement that no longer verifies drops the stamp on the next merge.
    let mut rejected = merged.clone();
    rejected.merge(&account, |_| false).unwrap();
    assert!(!rejected.has_stamp("early-supporter"));
    assert!(
        rejected.has_stamp("first-light"),
        "local stamps need no proof"
    );
}

#[test]
fn a_verified_copy_of_a_stamp_replaces_an_unverified_one() {
    let mut local = passport(1);
    local.award_eligible(&Context { now: 5, ..ALPHA });
    let mut account = passport(1);
    account
        .award("first-light", AwardSource::Account, Some(entitlement()), 9)
        .unwrap();
    local.merge(&account, |_| true).unwrap();
    assert_eq!(local.stamps().len(), 1);
    assert_eq!(local.stamps()[0].source, AwardSource::Account);
    assert!(local.stamps()[0].entitlement.is_some());
}

#[test]
fn passports_of_different_accounts_do_not_merge() {
    let mut first = passport(1);
    first.link_account("account-a", 2).unwrap();
    let mut second = passport(1);
    second.link_account("account-b", 2).unwrap();
    let before = first.clone();
    assert_eq!(
        first.merge(&second, |_| true),
        Err(MergeError::DifferentAccounts)
    );
    assert_eq!(first, before, "a refused merge changes nothing");
}
