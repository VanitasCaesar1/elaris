// SPDX-License-Identifier: GPL-3.0-only

//! Elaris Passport: a personal membership card kept on this device, with the stamps it collects.
//!
//! A Passport is created on first launch with a random identifier and needs no account, network or
//! personal details. Everything recorded locally is unverified: dates come from this device's clock,
//! and only stamps that need no proof are awarded here. Restricted stamps arrive with a signed
//! entitlement through a future Elaris account; see `docs/passport.md` for that contract.
//!
//! - [`stamps`]: the catalogue of stamps and their artwork.
//! - [`award`]: which stamps this installation may award.
//! - [`account`]: linking to an account and merging another device's Passport.
//! - [`card`]: the public face of a Passport, which is all the interface draws or exports.

pub mod account;
pub mod award;
pub mod card;
pub mod stamps;

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub use account::AccountLink;

/// The file's format. A newer one is not read, so it is never overwritten with less.
pub const SCHEMA_VERSION: u32 = 1;
/// What the card calls someone before they choose a name.
pub const DEFAULT_NAME: &str = "Explorer";
/// The longest display name, in characters.
pub const NAME_LIMIT: usize = 32;

/// A Passport's identifier: a random version 4 UUID, generated once and kept for good.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PassportId(String);

impl PassportId {
    pub fn generate() -> Self {
        let mut bytes = random_bytes();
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

/// Sixteen random bytes from the operating system, or from the standard library's randomly seeded
/// hasher if that can't be read.
fn random_bytes() -> [u8; 16] {
    use std::io::Read;
    let mut bytes = [0; 16];
    if std::fs::File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut bytes))
        .is_ok()
    {
        return bytes;
    }
    use std::hash::{BuildHasher, RandomState};
    let nanos = now_nanos();
    let high = RandomState::new().hash_one(nanos);
    let low = RandomState::new().hash_one((nanos, std::process::id()));
    bytes[..8].copy_from_slice(&high.to_le_bytes());
    bytes[8..].copy_from_slice(&low.to_le_bytes());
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

/// Where a Passport began. Recorded once and carried through every merge, so the original date and
/// what vouches for it survive moving to an account.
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

/// How a stamp reached this Passport.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AwardSource {
    /// This installation awarded it under the catalogue's local rules.
    Local,
    /// An Elaris account issued it with a signed entitlement.
    Account,
}

/// A server-signed proof that a stamp was earned. Elaris stores it untouched; the account
/// integration checks it. It never leaves the device in an export.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entitlement {
    /// The signing key, so keys can be rotated.
    pub key_id: String,
    pub payload: String,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarnedStamp {
    /// A [`stamps::StampDefinition::id`].
    pub id: String,
    /// Seconds since the Unix epoch.
    pub awarded: u64,
    pub source: AwardSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entitlement: Option<Entitlement>,
}

/// Why a stamp could not be added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AwardError {
    /// The catalogue has no such stamp.
    Unknown,
    /// The stamp needs an entitlement from an account.
    Unverified,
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
    stamps: Vec<EarnedStamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account: Option<AccountLink>,
}

impl Passport {
    /// A new Passport, created at `now` by `app_version`.
    pub fn new(id: PassportId, now: u64, app_version: &str) -> Self {
        Self {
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
            account: None,
        }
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

    pub fn stamps(&self) -> &[EarnedStamp] {
        &self.stamps
    }

    pub fn has_stamp(&self, id: &str) -> bool {
        self.stamps.iter().any(|stamp| stamp.id == id)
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

    /// Adds a catalogued stamp. A restricted stamp needs an entitlement from an account; nothing
    /// local can add one. Holding the stamp already changes nothing, so awarding twice is safe.
    /// Reports whether it was added.
    pub fn award(
        &mut self,
        id: &str,
        source: AwardSource,
        entitlement: Option<Entitlement>,
        now: u64,
    ) -> Result<bool, AwardError> {
        let definition = stamps::find(id).ok_or(AwardError::Unknown)?;
        if definition.restricted() && (source != AwardSource::Account || entitlement.is_none()) {
            return Err(AwardError::Unverified);
        }
        if self.has_stamp(id) {
            return Ok(false);
        }
        self.stamps.push(EarnedStamp {
            id: id.to_owned(),
            awarded: now,
            source,
            entitlement,
        });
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

    /// Repairs what a hand-edited or merged file could get wrong: a name that breaks the rules, or a
    /// stamp listed twice, of which the earlier award is kept.
    fn normalize(&mut self) {
        self.display_name = self.display_name.as_deref().and_then(clean_name);
        self.stamps.sort_by_key(|stamp| stamp.awarded);
        let mut seen = std::collections::HashSet::new();
        self.stamps.retain(|stamp| seen.insert(stamp.id.clone()));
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

/// Brings a decoded file to [`SCHEMA_VERSION`]. Each future format adds a step here, so files from
/// every release stay readable.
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
    // Format 1 is the first; later formats migrate from it here.
    if version < 1 {
        return Err(invalid(format!("unknown Passport format {version}")));
    }
    value["version"] = SCHEMA_VERSION.into();
    Ok(value)
}

fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

#[cfg(test)]
mod tests;
