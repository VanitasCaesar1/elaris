// SPDX-License-Identifier: GPL-3.0-only

use std::io;

use ed25519_dalek::{Signer, SigningKey};

use super::card::{Authenticity, Collected, Date, Placement};
use super::entitlement::{FORMAT_VERSION, PRODUCTION_KEYS};
use super::stamps::THE_ORBIT;
use super::*;

/// A signing key that exists only in this test fixture, never in a trust list the browser ships.
const TEST_SECRET: [u8; 32] = [7; 32];
const OTHER_SECRET: [u8; 32] = [9; 32];
const ISSUER: &str = "test.authority.elaris";

fn trusted(secret: [u8; 32], key_id: &'static str) -> TrustedKey {
    TrustedKey {
        issuer: ISSUER,
        key_id,
        public_key: SigningKey::from_bytes(&secret).verifying_key().to_bytes(),
    }
}

fn trust() -> [TrustedKey; 1] {
    [trusted(TEST_SECRET, "test-1")]
}

fn passport(created: u64) -> Passport {
    Passport::new(PassportId::generate(), created, "0.1.0-alpha.2")
}

fn signed(passport: &Passport, id: &str, stamp: &str, issued_at: u64) -> Entitlement {
    let mut entitlement = Entitlement {
        version: FORMAT_VERSION,
        id: id.into(),
        stamp: stamp.into(),
        passport: passport.id().clone(),
        issued_at,
        key_id: "test-1".into(),
        issuer: ISSUER.into(),
        signature: [0; 64],
    };
    entitlement.signature = SigningKey::from_bytes(&TEST_SECRET)
        .sign(&entitlement.signed_payload())
        .to_bytes();
    entitlement
}

fn drawn(passport: &Passport, trust: &[TrustedKey]) -> Vec<&'static str> {
    passport
        .card(trust)
        .stamps
        .iter()
        .map(|stamp| stamp.definition.id)
        .collect()
}

#[test]
fn a_new_passport_is_anonymous_and_holds_the_orbit() {
    let passport = passport(100);
    assert_eq!(passport.display_name(), DEFAULT_NAME);
    assert_eq!(passport.created().at, 100);
    assert_eq!(passport.created().source, OriginSource::Local);
    assert_eq!(passport.local_stamps().len(), 1);
    assert_eq!(passport.local_stamps()[0].id, THE_ORBIT);
    assert_eq!(passport.local_stamps()[0].awarded, 100);
    assert!(passport.entitlements().is_empty());
    assert!(passport.account().is_none());
    let card = passport.card(&[]);
    assert_eq!(drawn(&passport, &[]), [THE_ORBIT]);
    assert_eq!(card.stamps[0].authenticity, Authenticity::Local);
    assert_eq!(card.designation, "Member");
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
    let grant = signed(&original, "ent-1", "contributor", 400);
    original.add_entitlement(grant.clone(), &trust()).unwrap();
    std::fs::write(&path, original.encode()).unwrap();

    let restored = Passport::load(&path).unwrap().unwrap();
    assert_eq!(restored, original);
    assert_eq!(restored.entitlements(), [grant], "stored exactly as issued");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn names_are_cleaned_and_empty_names_restore_the_default() {
    let mut passport = passport(1);
    assert!(passport.set_display_name("  Ada \t\n  Lovelace  ", 2));
    assert_eq!(passport.display_name(), "Ada Lovelace");
    assert_eq!(passport.modified(), 2);
    assert!(!passport.set_display_name("Ada Lovelace", 3), "unchanged");
    passport.set_display_name("Wolfeschlegelsteinhausenbergerdorff the Elder", 4);
    assert_eq!(passport.display_name().chars().count(), NAME_LIMIT);
    passport.set_display_name("名前がとても長いユーザー🙂", 5);
    assert_eq!(passport.display_name(), "名前がとても長いユーザー🙂");
    assert!(passport.set_display_name("   ", 6));
    assert_eq!(passport.display_name(), DEFAULT_NAME);
}

#[test]
fn appearance_changes_are_recorded() {
    let mut passport = passport(1);
    let appearance = Appearance {
        palette: Palette::Ember,
        artwork: Artwork::Horizon,
    };
    assert!(passport.set_appearance(appearance, 9));
    assert!(!passport.set_appearance(appearance, 10));
    assert_eq!(passport.modified(), 9);
    assert_eq!(passport.card(&[]).appearance, appearance);
}

#[test]
fn local_records_of_exclusive_stamps_are_never_official() {
    // Someone edits their own file to claim exclusive stamps: accepted, but they stay unofficial.
    let mut text: serde_json::Value = serde_json::from_str(&passport(1).encode()).unwrap();
    text["stamps"] = serde_json::json!([
        { "id": "founding_100", "awarded": 1 },
        { "id": "first_light", "awarded": 1 },
    ]);
    let edited = Passport::decode(&text.to_string()).unwrap();
    assert_eq!(drawn(&edited, &trust()), [THE_ORBIT]);
    assert_eq!(edited.card(&trust()).designation, "Member");
    assert!(edited.account_import().entitlements.is_empty());
}

#[test]
fn a_valid_entitlement_grants_a_verified_stamp() {
    let mut passport = passport(1);
    let grant = signed(&passport, "ent-1", "founding_100", 50);
    assert_eq!(
        grant.verify(passport.id(), &trust()).unwrap().id,
        "founding_100"
    );
    assert_eq!(passport.add_entitlement(grant, &trust()), Ok(true));
    let card = passport.card(&trust());
    assert_eq!(drawn(&passport, &trust()), ["founding_100", THE_ORBIT]);
    assert_eq!(card.stamps[0].authenticity, Authenticity::Verified);
    assert_eq!(card.stamps[0].earned, Date::from_unix(50));
    assert_eq!(card.designation, "Founding member");
}

#[test]
fn exclusive_stamps_fail_closed_without_production_keys() {
    assert!(
        PRODUCTION_KEYS.is_empty(),
        "no authority keys are provisioned yet"
    );
    let mut passport = passport(1);
    let grant = signed(&passport, "ent-1", "early_supporter", 2);
    assert_eq!(
        grant.verify(passport.id(), PRODUCTION_KEYS),
        Err(EntitlementError::UntrustedIssuer)
    );
    assert!(
        passport
            .add_entitlement(grant.clone(), PRODUCTION_KEYS)
            .is_err()
    );
    // Even stored, it doesn't verify against the shipped trust list.
    passport.add_entitlement(grant, &trust()).unwrap();
    assert_eq!(drawn(&passport, PRODUCTION_KEYS), [THE_ORBIT]);
}

#[test]
fn tampered_or_misdirected_entitlements_are_rejected() {
    let passport = passport(1);
    let other = self::passport(1);
    let grant = signed(&passport, "ent-1", "contributor", 2);
    let check = |entitlement: &Entitlement| entitlement.verify(passport.id(), &trust());
    assert!(check(&grant).is_ok());

    let mut forged = grant.clone();
    forged.signature[0] ^= 1;
    assert_eq!(check(&forged), Err(EntitlementError::BadSignature));

    for change in [
        |e: &mut Entitlement| e.stamp = "founding_100".into(),
        |e: &mut Entitlement| e.issued_at += 1,
        |e: &mut Entitlement| e.id = "ent-2".into(),
    ] {
        let mut modified = grant.clone();
        change(&mut modified);
        assert_eq!(check(&modified), Err(EntitlementError::BadSignature));
    }

    let mut unknown_key = grant.clone();
    unknown_key.key_id = "test-2".into();
    assert_eq!(check(&unknown_key), Err(EntitlementError::UnknownKey));

    let mut untrusted = grant.clone();
    untrusted.issuer = "someone.else".into();
    assert_eq!(check(&untrusted), Err(EntitlementError::UntrustedIssuer));

    assert_eq!(
        grant.verify(other.id(), &trust()),
        Err(EntitlementError::WrongPassport)
    );

    // A trust list whose key under that id is a different key.
    let impostor = [trusted(OTHER_SECRET, "test-1")];
    assert_eq!(
        grant.verify(passport.id(), &impostor),
        Err(EntitlementError::BadSignature)
    );

    let mut newer = grant.clone();
    newer.version = FORMAT_VERSION + 1;
    assert_eq!(check(&newer), Err(EntitlementError::UnsupportedVersion));

    let mut empty = grant.clone();
    empty.id.clear();
    assert_eq!(check(&empty), Err(EntitlementError::InvalidEncoding));

    let unknown = signed(&passport, "ent-3", "made_up", 2);
    assert_eq!(check(&unknown), Err(EntitlementError::UnknownStamp));
    let local = signed(&passport, "ent-4", THE_ORBIT, 2);
    assert_eq!(check(&local), Err(EntitlementError::NotExclusive));
}

#[test]
fn the_signed_payload_is_unambiguous() {
    let passport = passport(1);
    let a = signed(&passport, "ab", "contributor", 2);
    let mut b = a.clone();
    // Moving bytes between neighbouring fields must change what is signed.
    b.id = "a".into();
    b.stamp = "bcontributor".into();
    assert_ne!(a.signed_payload(), b.signed_payload());
    assert_eq!(a.signed_payload(), a.clone().signed_payload());
}

#[test]
fn duplicate_entitlements_are_stored_once() {
    let mut passport = passport(1);
    let first = signed(&passport, "ent-1", "contributor", 20);
    let reissued = signed(&passport, "ent-2", "contributor", 10);
    assert_eq!(passport.add_entitlement(first.clone(), &trust()), Ok(true));
    assert_eq!(passport.add_entitlement(first, &trust()), Ok(false));
    assert_eq!(passport.add_entitlement(reissued, &trust()), Ok(true));
    assert_eq!(passport.entitlements().len(), 2);
    let card = passport.card(&trust());
    assert_eq!(drawn(&passport, &trust()), ["contributor", THE_ORBIT]);
    assert_eq!(card.stamps[0].earned, Date::from_unix(10), "earliest grant");

    let mut text: serde_json::Value = serde_json::from_str(&passport.encode()).unwrap();
    let copy = text["entitlements"][0].clone();
    text["entitlements"].as_array_mut().unwrap().push(copy);
    assert_eq!(
        Passport::decode(&text.to_string())
            .unwrap()
            .entitlements()
            .len(),
        2
    );
}

#[test]
fn format_1_passports_migrate_without_becoming_official() {
    let id = PassportId::generate();
    let legacy = format!(
        r#"{{"version":1,"id":"{}","display_name":"Ada","created":{{"at":5,"source":"local","app_version":"0.1.0-alpha.2"}},
        "modified":9,"appearance":{{"palette":"nocturne","artwork":"orbit"}},
        "stamps":[{{"id":"first-light","awarded":6,"source":"local"}},
                  {{"id":"early-supporter","awarded":7,"source":"account","entitlement":{{"key_id":"k","payload":"p","signature":"s"}}}}],
        "account":{{"account_id":"user_123","linked_at":8}}}}"#,
        id.as_str()
    );
    let passport = Passport::decode(&legacy).unwrap();
    assert_eq!(passport.id(), &id);
    assert_eq!(passport.display_name(), "Ada");
    assert_eq!(passport.created().at, 5);
    assert_eq!(passport.appearance().palette, Palette::Nocturne);
    assert_eq!(passport.account().unwrap().user_id, "user_123");
    let ids: Vec<&str> = passport
        .local_stamps()
        .iter()
        .map(|stamp| stamp.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [THE_ORBIT, "first_light", "early_supporter"],
        "kept as local records"
    );
    assert!(passport.entitlements().is_empty(), "nothing was signed");
    assert_eq!(drawn(&passport, &trust()), [THE_ORBIT]);
    assert!(passport.encode().contains("\"version\": 2"));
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
fn unknown_stamps_are_kept_and_the_orbit_is_restored() {
    let id = PassportId::generate();
    let minimal = format!(
        r#"{{"version":2,"id":"{}","created":{{"at":5,"source":"local","app_version":"1.0.0"}},"modified":5,
        "stamps":[{{"id":"from_the_future","awarded":6}}]}}"#,
        id.as_str()
    );
    let passport = Passport::decode(&minimal).unwrap();
    assert_eq!(passport.appearance(), Appearance::default());
    assert!(
        passport
            .local_stamps()
            .iter()
            .any(|stamp| stamp.id == "from_the_future")
    );
    assert_eq!(drawn(&passport, &[]), [THE_ORBIT]);
    assert_eq!(passport.card(&[]).edition, "EDITION 1");
}

#[test]
fn corrupted_files_are_errors_not_panics() {
    for text in [
        "",
        "{",
        "null",
        "[]",
        r#"{"version":2}"#,
        r#"{"version":2,"id":"nope","created":{"at":1,"source":"local","app_version":""},"modified":1}"#,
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
    let grant = signed(&passport, "ent-secret-id", "early_supporter", 3);
    passport.add_entitlement(grant.clone(), &trust()).unwrap();
    passport.link_account("user_clerk_123", 4).unwrap();

    let card = passport.card(&trust());
    let shown = format!("{card:?}");
    let signature: String = grant.signature.iter().map(|b| format!("{b:02x}")).collect();
    for secret in [
        passport.id().as_str(),
        "user_clerk_123",
        "ent-secret-id",
        ISSUER,
        "test-1",
        signature.as_str(),
    ] {
        assert!(!shown.contains(secret), "the card leaks {secret}");
    }
    assert_eq!(card.name, "Ada");
    assert_eq!(card.edition, "ALPHA");
    assert_eq!(card.joined.year, 2026);
}

#[test]
fn stamp_placement_is_deterministic_and_restrained() {
    for stamp in stamps::CATALOGUE {
        let placement = Placement::of(stamp.id);
        assert_eq!(placement, Placement::of(stamp.id));
        let tilt = placement.rotate.abs();
        assert!(
            (card::MIN_TILT..=card::MAX_TILT).contains(&tilt),
            "{}",
            stamp.id
        );
        assert!(placement.dx.abs() <= card::MAX_NUDGE_X);
        assert!(placement.dy.abs() <= card::MAX_NUDGE_Y);
    }
    assert_eq!(
        Placement::of(THE_ORBIT),
        passport(1).card(&[]).stamps[0].placement
    );
    let distinct: std::collections::HashSet<u32> = stamps::CATALOGUE
        .iter()
        .map(|stamp| Placement::of(stamp.id).rotate.to_bits())
        .collect();
    assert_eq!(
        distinct.len(),
        stamps::CATALOGUE.len(),
        "each sits its own way"
    );
}

#[test]
fn the_compact_card_features_a_few_stamps() {
    let mut passport = passport(1);
    for (index, id) in ["founding_100", "early_supporter", "contributor"]
        .iter()
        .enumerate()
    {
        let grant = signed(&passport, &format!("ent-{index}"), id, 2);
        passport.add_entitlement(grant, &trust()).unwrap();
    }
    let card = passport.card(&trust());
    assert_eq!(card.featured().len(), card::CARD_STAMPS);
    assert_eq!(card.more(), 1);
}

#[test]
fn the_collection_reports_every_stamps_state() {
    let passport = passport(1);
    for (definition, state) in passport.collection(&[]) {
        let expected = match definition.id {
            THE_ORBIT => "collected",
            "first_orbit" | "anniversary_1" => "not yet",
            _ => "not collected",
        };
        let actual = match state {
            Collected::Yes(_) => "collected",
            Collected::NotYetAvailable => "not yet",
            Collected::No => "not collected",
        };
        assert_eq!(actual, expected, "{}", definition.id);
    }
}

#[test]
fn linking_carries_preferences_and_entitlements_but_never_local_stamps() {
    let mut passport = passport(7);
    passport.set_display_name("Ada", 8);
    let grant = signed(&passport, "ent-1", "contributor", 9);
    passport.add_entitlement(grant.clone(), &trust()).unwrap();
    let (id, created) = (passport.id().clone(), passport.created().clone());

    assert_eq!(passport.link_account("user_a", 50), Ok(true));
    assert_eq!(passport.link_account("user_a", 60), Ok(false));
    assert_eq!(
        passport.link_account("user_b", 70),
        Err(account::LinkError::AlreadyLinked)
    );
    assert_eq!(passport.id(), &id);
    assert_eq!(passport.created(), &created);

    let import = passport.account_import();
    assert_eq!(import.passport, id);
    assert_eq!(import.display_name.as_deref(), Some("Ada"));
    assert_eq!(import.created, created);
    assert_eq!(import.entitlements, [grant], "candidates, unchanged");
    assert!(
        !format!("{import:?}").contains(THE_ORBIT),
        "local stamps are never carried"
    );
}

#[test]
fn dates() {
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
fn offline_anniversaries_require_a_release_and_a_valid_window() {
    use stamps::AnniversaryWindow;
    const YEAR: u64 = 365 * 86_400;
    let mut passport = passport(0);
    let window = AnniversaryWindow {
        year: 1,
        opens: YEAR,
        closes: YEAR + 86_400,
    };
    let early = AnniversaryWindow {
        opens: YEAR - 1,
        ..window
    };
    assert!(
        passport
            .award_anniversaries(YEAR, None, &[window])
            .is_empty()
    );
    assert!(passport.award_anniversaries(YEAR, Some(0), &[]).is_empty());
    assert!(
        passport
            .award_anniversaries(YEAR, Some(0), &[early])
            .is_empty()
    );
    assert!(
        passport
            .award_anniversaries(YEAR - 1, Some(0), &[window])
            .is_empty()
    );
    assert!(
        passport
            .award_anniversaries(window.closes, Some(0), &[window])
            .is_empty()
    );
    assert_eq!(
        passport.award_anniversaries(YEAR, Some(0), &[window, window]),
        ["anniversary_1"]
    );
    assert!(
        passport
            .award_anniversaries(YEAR + 1, Some(0), &[window])
            .is_empty()
    );
    assert!(passport.entitlements().is_empty());
}

#[test]
fn offline_card_ignores_legacy_anniversaries_and_signed_exclusives() {
    let mut value = serde_json::to_value(passport(0)).unwrap();
    value["stamps"] = serde_json::json!([{"id":"anniversary_1","awarded":0}]);
    let mut passport = Passport::decode(&value.to_string()).unwrap();
    let grant = signed(&passport, "fixture", "contributor", 0);
    passport.add_entitlement(grant, &trust()).unwrap();
    assert_eq!(
        passport
            .offline_card()
            .stamps
            .iter()
            .map(|s| s.definition.id)
            .collect::<Vec<_>>(),
        [THE_ORBIT]
    );
    assert_eq!(passport.entitlements().len(), 1);
}
