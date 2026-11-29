// SPDX-License-Identifier: GPL-3.0-only

//! The stamp catalogue: every stamp a Passport can hold, its artwork, and who may earn it.
//!
//! A stamp's `id` is stored in Passport files and, later, by an account service, so it never
//! changes once released. Stamps a newer Elaris defines stay in a Passport an older one reads,
//! but only catalogued stamps are drawn.

/// When a stamp can be earned, in seconds since the Unix epoch: `start` inclusive, `end` exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub start: u64,
    pub end: u64,
}

impl Window {
    pub fn contains(self, at: u64) -> bool {
        (self.start..self.end).contains(&at)
    }
}

/// The public release period that earns First Orbit. Unset until the release date is announced, so
/// the stamp stays inactive.
pub const PUBLIC_RELEASE: Option<Window> = None;
/// The first anniversary of the public release, which earns Anniversary I. Unset until then.
pub const FIRST_ANNIVERSARY: Option<Window> = None;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    /// A moment in Elaris's history the user was there for.
    Milestone,
    /// Standing with the project before release, which only the project can confirm.
    Membership,
    Community,
}

/// What this installation can check on its own to award a stamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eligibility {
    /// Running a pre-release build whose version carries this tag, such as `alpha`.
    Prerelease(&'static str),
    /// Using Elaris during the stamp's [`StampDefinition::window`].
    During,
    /// Never awarded locally: it arrives with a signed entitlement from an Elaris account.
    Granted,
}

/// What proves a stamp was earned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verification {
    /// Nothing: the installation awards it, and it claims no more than that.
    Local,
    /// A server-signed entitlement, checked when an account syncs it.
    Entitlement,
}

#[derive(Debug, PartialEq, Eq)]
pub struct StampDefinition {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// One-colour SVG; the card inks it in its palette.
    pub artwork: &'static str,
    pub category: Category,
    pub eligibility: Eligibility,
    pub window: Option<Window>,
    pub verification: Verification,
}

impl StampDefinition {
    /// Whether a stamp must come with a verified entitlement.
    pub fn restricted(&self) -> bool {
        self.verification == Verification::Entitlement
    }
}

macro_rules! artwork {
    ($name:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/passport/stamps/",
            $name,
            ".svg"
        ))
    };
}

/// Every stamp, in the order the Passport shows them.
pub static CATALOGUE: &[StampDefinition] = &[
    StampDefinition {
        id: "founding-100",
        name: "Founding 100",
        description: "One of the first hundred people on the Elaris waitlist.",
        artwork: artwork!("founding-100"),
        category: Category::Membership,
        eligibility: Eligibility::Granted,
        window: None,
        verification: Verification::Entitlement,
    },
    StampDefinition {
        id: "early-supporter",
        name: "Early Supporter",
        description: "Joined the Elaris waitlist before its first release.",
        artwork: artwork!("early-supporter"),
        category: Category::Membership,
        eligibility: Eligibility::Granted,
        window: None,
        verification: Verification::Entitlement,
    },
    StampDefinition {
        id: "contributor",
        name: "Contributor",
        description: "Helped build Elaris with a contribution to the project.",
        artwork: artwork!("contributor"),
        category: Category::Community,
        eligibility: Eligibility::Granted,
        window: None,
        verification: Verification::Entitlement,
    },
    StampDefinition {
        id: "first-light",
        name: "First Light",
        description: "Used an Elaris alpha, before its public release.",
        artwork: artwork!("first-light"),
        category: Category::Milestone,
        eligibility: Eligibility::Prerelease("alpha"),
        window: None,
        verification: Verification::Local,
    },
    StampDefinition {
        id: "first-orbit",
        name: "First Orbit",
        description: "Used Elaris in the days of its public release.",
        artwork: artwork!("first-orbit"),
        category: Category::Milestone,
        eligibility: Eligibility::During,
        window: PUBLIC_RELEASE,
        verification: Verification::Local,
    },
    StampDefinition {
        id: "anniversary-1",
        name: "Anniversary I",
        description: "Used Elaris on the first anniversary of its public release.",
        artwork: artwork!("anniversary-1"),
        category: Category::Milestone,
        eligibility: Eligibility::During,
        window: FIRST_ANNIVERSARY,
        verification: Verification::Local,
    },
];

pub fn find(id: &str) -> Option<&'static StampDefinition> {
    CATALOGUE.iter().find(|stamp| stamp.id == id)
}

/// Where a stamp's position in [`CATALOGUE`] puts it; unknown stamps go last.
pub(super) fn rank(id: &str) -> usize {
    CATALOGUE
        .iter()
        .position(|stamp| stamp.id == id)
        .unwrap_or(CATALOGUE.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_artwork_is_one_colour_svg() {
        for (index, stamp) in CATALOGUE.iter().enumerate() {
            assert!(
                CATALOGUE[index + 1..]
                    .iter()
                    .all(|other| other.id != stamp.id),
                "{} is listed twice",
                stamp.id
            );
            assert!(stamp.artwork.starts_with("<svg"), "{}", stamp.id);
            assert!(!stamp.artwork.contains("<text"), "{} needs fonts", stamp.id);
            assert!(!stamp.artwork.contains("href"), "{} links out", stamp.id);
        }
    }

    #[test]
    fn membership_and_community_stamps_need_an_entitlement() {
        for stamp in CATALOGUE {
            let granted = stamp.eligibility == Eligibility::Granted;
            assert_eq!(granted, stamp.restricted(), "{}", stamp.id);
            if stamp.category != Category::Milestone {
                assert!(stamp.restricted(), "{}", stamp.id);
            }
        }
    }
}
