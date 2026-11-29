// SPDX-License-Identifier: GPL-3.0-only

//! Elaris Passport: a personal membership card kept on this device, with the stamps it collects.
//!
//! A Passport is created on first launch with a random identifier and needs no account, network or
//! personal details. Local data is not a security boundary: Elaris is open source, and someone who
//! edits their own Passport to show unofficial stamps only changes what their browser shows. So
//! the model keeps two things apart:
//!
//! - **Local stamps** the browser recorded, such as The Orbit at creation. They're never proof of
//!   anything and never become official account stamps.
//! - **Entitlements** an Elaris stamp authority signed. Only those that verify count as official,
//!   and an account service validates them again before trusting them.
//!
//! - [`stamps`]: the catalogue and its artwork.
//! - [`entitlement`]: the signed entitlement format and its verification.
//! - [`account`]: what linking a Passport to an account may carry.
//! - [`card`]: the public face of a Passport, which is all the interface draws or exports.
//!
//! See `docs/passport.md` for the security boundary and the future account contract.

pub mod account;
pub mod card;
pub mod entitlement;
pub mod stamps;

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub use account::AccountLink;
pub use entitlement::{Entitlement, EntitlementError, TrustedKey};

/// The file's format. A newer one is not read, so it is never overwritten with less.
pub const SCHEMA_VERSION: u32 = 2;
/// What the card calls someone before they choose a name.
pub const DEFAULT_NAME: &str = "Explorer";
/// The longest display name, in characters.
pub const NAME_LIMIT: usize = 32;

/// A Passport's identifier: a random version 4 UUID, generated once and kept for good. It's
/// independent of any account identifier.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PassportId(String);

impl PassportId {
    pub fn generate() -> Self {
        let mut bytes = random_bytes::<16>();
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(format!(
            "{}-{}-{}-{}-{}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        ))
    }

    /// A canonical lowercase hyphenated UUID, or none.
    pub fn parse(text: &str) -> Option<Self> {
        let groups: Vec<&str> = text.split('-').collect();
        let canonical = groups.iter().map(|group| group.len()).eq([8, 4, 4, 4, 12])
            && groups.iter().all(|group| {
                group
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            });
        canonical.then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PassportId {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        Self::parse(&text).ok_or_else(|| format!("invalid passport id {text:?}"))
    }
}

impl From<PassportId> for String {
    fn from(id: PassportId) -> Self {
        id.0
    }
}

/// Random bytes from the operating system, or from the standard library's randomly seeded hasher
/// if that can't be read.
fn random_bytes<const N: usize>() -> [u8; N] {
    use std::io::Read;
    let mut bytes = [0; N];
    if std::fs::File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut bytes))
        .is_ok()
    {
        return bytes;
    }
    use std::hash::{BuildHasher, RandomState};
    for (index, chunk) in bytes.chunks_mut(8).enumerate() {
        let word = RandomState::new().hash_one((now_nanos(), std::process::id(), index));
        chunk.copy_from_slice(&word.to_le_bytes()[..chunk.len()]);
    }
    bytes
}

fn now_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos())
}

/// Seconds since the Unix epoch, by this device's clock.
pub fn now() -> u64 {
    (now_nanos() / 1_000_000_000) as u64
}

/// Fixed-size byte arrays as lowercase hex in the JSON.
pub(crate) mod hex {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub(crate) fn serialize<S: Serializer, const N: usize>(
        bytes: &[u8; N],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let text: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        serializer.serialize_str(&text)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>, const N: usize>(
        deserializer: D,
    ) -> Result<[u8; N], D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.len() != N * 2 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(D::Error::custom(format!("expected {} hex digits", N * 2)));
        }
        let mut bytes = [0; N];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .map_err(D::Error::custom)?;
        }
        Ok(bytes)
    }
}

/// Where a Passport began. Recorded once and kept, so the original date and what vouches for it
/// survive linking to an account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    /// Seconds since the Unix epoch.
    pub at: u64,
    pub source: OriginSource,
    /// The Elaris version that created it.
    pub app_version: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginSource {
    /// This device's clock, which nothing checks.
    Local,
}

/// The artwork's colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Palette {
    #[default]
    Lagoon,
    Dusk,
    Ember,
    Glacier,
    Meadow,
    Nocturne,
}

impl Palette {
    pub const ALL: [Self; 6] = [
        Self::Lagoon,
        Self::Dusk,
        Self::Ember,
        Self::Glacier,
        Self::Meadow,
        Self::Nocturne,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lagoon => "Lagoon",
            Self::Dusk => "Dusk",
            Self::Ember => "Ember",
            Self::Glacier => "Glacier",
            Self::Meadow => "Meadow",
            Self::Nocturne => "Nocturne",
        }
    }
}

/// The artwork's shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Artwork {
    #[default]
    Arch,
    Orbit,
    Horizon,
}

impl Artwork {
    pub const ALL: [Self; 3] = [Self::Arch, Self::Orbit, Self::Horizon];

    pub fn label(self) -> &'static str {
        match self {
            Self::Arch => "Arch",
            Self::Orbit => "Orbit",
            Self::Horizon => "Horizon",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Appearance {
    #[serde(default)]
    pub palette: Palette,
    #[serde(default)]
    pub artwork: Artwork,
}

/// A stamp the browser recorded itself. Unofficial by nature: proof of nothing, and never carried
/// to an account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalStamp {
    /// A [`stamps::StampDefinition::id`].
    pub id: String,
    /// Seconds since the Unix epoch, by this device's clock.
    pub awarded: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passport {
    version: u32,
    id: PassportId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
    created: Origin,
    /// When the owner last changed the name or appearance, in seconds since the Unix epoch.
    modified: u64,
    #[serde(default)]
    appearance: Appearance,
    #[serde(default)]
    stamps: Vec<LocalStamp>,
    /// Offline anniversary awards, separate from legacy stamp records and signed grants.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    anniversaries: Vec<LocalStamp>,
    /// Signed grants, stored exactly as issued.
    #[serde(default)]
    entitlements: Vec<Entitlement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account: Option<AccountLink>,
}

impl Passport {
    /// A new Passport, created at `now` by `app_version`, holding The Orbit.
    pub fn new(id: PassportId, now: u64, app_version: &str) -> Self {
        let mut passport = Self {
            version: SCHEMA_VERSION,
            id,
            display_name: None,
            created: Origin {
                at: now,
                source: OriginSource::Local,
                app_version: app_version.to_owned(),
            },
            modified: now,
            appearance: Appearance::default(),
            stamps: Vec::new(),
            anniversaries: Vec::new(),
            entitlements: Vec::new(),
            account: None,
        };
        passport.normalize();
        passport
    }

    pub fn id(&self) -> &PassportId {
        &self.id
    }

    pub fn created(&self) -> &Origin {
        &self.created
    }

    pub fn modified(&self) -> u64 {
        self.modified
    }

    /// The chosen name, or [`DEFAULT_NAME`].
    pub fn display_name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(DEFAULT_NAME)
    }

    /// Whether the owner has chosen a name.
    pub fn has_name(&self) -> bool {
        self.display_name.is_some()
    }

    pub fn appearance(&self) -> Appearance {
        self.appearance
    }

    /// Records the configured anniversaries eligible on this device, once per stamp.
    pub fn award_anniversaries(
        &mut self,
        now: u64,
        release: Option<u64>,
        windows: &[stamps::AnniversaryWindow],
    ) -> Vec<&'static str> {
        let Some(release) = release else {
            return Vec::new();
        };
        let mut awarded = Vec::new();
        for window in windows
            .iter()
            .filter(|window| window.includes(release, now))
        {
            let Some(stamp) = stamps::CATALOGUE
                .iter()
                .find(|stamp| stamp.category == stamps::Category::Anniversary(window.year))
            else {
                continue;
            };
            if !self.anniversaries.iter().any(|held| held.id == stamp.id) {
                self.anniversaries.push(LocalStamp {
                    id: stamp.id.into(),
                    awarded: now,
                });
                awarded.push(stamp.id);
            }
        }
        awarded
    }

    pub fn local_stamps(&self) -> &[LocalStamp] {
        &self.stamps
    }

    pub fn entitlements(&self) -> &[Entitlement] {
        &self.entitlements
    }

    pub fn account(&self) -> Option<&AccountLink> {
        self.account.as_ref()
    }

    /// Sets the display name; an empty one restores the default. Reports whether it changed.
    pub fn set_display_name(&mut self, name: &str, now: u64) -> bool {
        let name = clean_name(name);
        if self.display_name == name {
            return false;
        }
        self.display_name = name;
        self.modified = now;
        true
    }

    /// Reports whether it changed.
    pub fn set_appearance(&mut self, appearance: Appearance, now: u64) -> bool {
        if self.appearance == appearance {
            return false;
        }
        self.appearance = appearance;
        self.modified = now;
        true
    }

    /// The entitlements that verify against `trust`, one per stamp (the earliest issued), with the
    /// stamps they grant.
    pub fn verified(
        &self,
        trust: &[TrustedKey],
    ) -> Vec<(&Entitlement, &'static stamps::StampDefinition)> {
        let mut verified: Vec<(&Entitlement, &'static stamps::StampDefinition)> = Vec::new();
        for entitlement in &self.entitlements {
            let Ok(stamp) = entitlement.verify(&self.id, trust) else {
                continue;
            };
            match verified.iter_mut().find(|(_, held)| held.id == stamp.id) {
                Some(held) if entitlement.issued_at < held.0.issued_at => {
                    *held = (entitlement, stamp)
                }
                Some(_) => {}
                None => verified.push((entitlement, stamp)),
            }
        }
        verified
    }

    /// Stores an entitlement that verifies against `trust`, unchanged. One already held (by its
    /// identifier) is not stored twice. Reports whether it was new.
    pub fn add_entitlement(
        &mut self,
        entitlement: Entitlement,
        trust: &[TrustedKey],
    ) -> Result<bool, EntitlementError> {
        entitlement.verify(&self.id, trust)?;
        if self
            .entitlements
            .iter()
            .any(|held| held.id == entitlement.id)
        {
            return Ok(false);
        }
        self.entitlements.push(entitlement);
        Ok(true)
    }

    /// The file's contents.
    pub fn encode(&self) -> String {
        serde_json::to_string_pretty(self).expect("a Passport always serializes")
    }

    /// Reads a Passport file, bringing an older format up to date.
    pub fn decode(text: &str) -> io::Result<Self> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(invalid)?;
        let mut passport: Self = serde_json::from_value(migrate(value)?).map_err(invalid)?;
        passport.normalize();
        Ok(passport)
    }

    /// Reads the Passport at `path`, or none if there isn't one yet.
    pub fn load(path: &Path) -> io::Result<Option<Self>> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::decode(&text).map(Some),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Restores what every Passport has and repairs what a hand-edited file could get wrong: The
    /// Orbit from its creation, a name that breaks the rules, a stamp or entitlement listed twice.
    fn normalize(&mut self) {
        self.display_name = self.display_name.as_deref().and_then(clean_name);
        if !self
            .stamps
            .iter()
            .any(|stamp| stamp.id == stamps::THE_ORBIT)
        {
            self.stamps.push(LocalStamp {
                id: stamps::THE_ORBIT.to_owned(),
                awarded: self.created.at,
            });
        }
        self.stamps.sort_by_key(|stamp| stamp.awarded);
        let mut seen = std::collections::HashSet::new();
        self.stamps.retain(|stamp| seen.insert(stamp.id.clone()));
        seen.clear();
        self.anniversaries
            .retain(|stamp| seen.insert(stamp.id.clone()));
        let mut seen = std::collections::HashSet::new();
        self.entitlements
            .retain(|entitlement| seen.insert(entitlement.id.clone()));
    }
}

/// A name with surrounding and repeated spaces and control characters removed, cut to
/// [`NAME_LIMIT`] characters; none if nothing is left.
pub fn clean_name(name: &str) -> Option<String> {
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    let joined: String = words.join(" ").chars().take(NAME_LIMIT).collect();
    let trimmed = joined.trim_end();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Brings a decoded file to [`SCHEMA_VERSION`], one format at a time, so files from every release
/// stay readable.
fn migrate(mut value: serde_json::Value) -> io::Result<serde_json::Value> {
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| invalid("the Passport has no version"))?;
    if version > u64::from(SCHEMA_VERSION) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("the Passport is from a newer Elaris (format {version})"),
        ));
    }
    if version < 1 {
        return Err(invalid(format!("unknown Passport format {version}")));
    }
    if version == 1 {
        migrate_from_1(&mut value);
    }
    value["version"] = SCHEMA_VERSION.into();
    Ok(value)
}

/// Format 1, from development builds: stamps used hyphenated ids, carried a source and an opaque
/// entitlement, and the account link named its id `account_id`. Every record becomes a local stamp:
/// nothing from format 1 was signed, so nothing becomes official.
fn migrate_from_1(value: &mut serde_json::Value) {
    if let Some(stamps) = value
        .get_mut("stamps")
        .and_then(serde_json::Value::as_array_mut)
    {
        for stamp in stamps.iter_mut() {
            let id = stamp.get("id").and_then(serde_json::Value::as_str);
            let awarded = stamp.get("awarded").cloned();
            if let (Some(id), Some(awarded)) = (id, awarded) {
                *stamp = serde_json::json!({ "id": id.replace('-', "_"), "awarded": awarded });
            }
        }
    }
    if let Some(account) = value
        .get_mut("account")
        .and_then(serde_json::Value::as_object_mut)
        && let Some(id) = account.remove("account_id")
    {
        account.insert("user_id".into(), id);
    }
}

fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

#[cfg(test)]
mod tests;
