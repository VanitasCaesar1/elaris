// SPDX-License-Identifier: GPL-3.0-only

//! The public face of a Passport: what the card shows and what an exported image contains.
//!
//! The interface draws only a [`Card`], so the identifier, account link and entitlements can't
//! reach the screen or a shared image.

use super::stamps::{self, StampDefinition};
use super::{Appearance, AwardSource, Passport};

/// The most stamps the compact card shows; the expanded view shows them all.
pub const CARD_STAMPS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub name: String,
    /// Small capitals under the name, earned from stamps and never chosen.
    pub designation: &'static str,
    /// The release the Passport was created in, such as `ALPHA`.
    pub edition: String,
    pub joined: Date,
    pub appearance: Appearance,
    /// Catalogued stamps in catalogue order.
    pub stamps: Vec<CardStamp>,
}

/// A stamp the card holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardStamp {
    pub definition: &'static StampDefinition,
    /// When it was awarded, by the clock that awarded it.
    pub earned: Date,
}

impl Card {
    /// The stamps the compact card has room for.
    pub fn featured(&self) -> &[CardStamp] {
        &self.stamps[..self.stamps.len().min(CARD_STAMPS)]
    }

    /// How many stamps the compact card leaves out.
    pub fn more(&self) -> usize {
        self.stamps.len().saturating_sub(CARD_STAMPS)
    }
}

impl Passport {
    pub fn card(&self) -> Card {
        let mut held: Vec<CardStamp> = self
            .stamps
            .iter()
            .filter_map(|stamp| {
                Some(CardStamp {
                    definition: stamps::find(&stamp.id)?,
                    earned: Date::from_unix(stamp.awarded),
                })
            })
            .collect();
        held.sort_by_key(|stamp| stamps::rank(stamp.definition.id));
        Card {
            name: self.display_name().to_owned(),
            designation: self.designation(),
            edition: edition(&self.created.app_version),
            joined: Date::from_unix(self.created.at),
            appearance: self.appearance,
            stamps: held,
        }
    }

    /// The highest standing the stamps confirm. Restricted designations need a stamp an account
    /// verified, so a hand-edited file can't claim one.
    fn designation(&self) -> &'static str {
        let verified = |id: &str| {
            self.stamps.iter().any(|stamp| {
                stamp.id == id
                    && stamp.source == AwardSource::Account
                    && stamp.entitlement.is_some()
            })
        };
        if verified("founding-100") {
            "Founding member"
        } else if verified("early-supporter") {
            "Early supporter"
        } else if verified("contributor") {
            "Contributor"
        } else if self.has_stamp("first-light") {
            "Alpha member"
        } else {
            "Member"
        }
    }
}

/// The release a version belongs to, for the card's edition label.
fn edition(version: &str) -> String {
    match super::award::prerelease(version) {
        Some(tag) => tag.to_uppercase(),
        None => {
            let major = version.split('.').next().unwrap_or("1");
            format!("EDITION {major}")
        }
    }
}

/// A calendar date in UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

impl Date {
    /// The UTC date of a time in seconds since the Unix epoch.
    pub fn from_unix(seconds: u64) -> Self {
        // Howard Hinnant's days-to-civil algorithm.
        let days = (seconds / 86_400) as i64 + 719_468;
        let era = days.div_euclid(146_097);
        let day_of_era = days.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
        let month = if shifted_month < 10 {
            shifted_month + 3
        } else {
            shifted_month - 9
        } as u32;
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Self { year, month, day }
    }

    /// Such as `29 November 2026`.
    pub fn long(self) -> String {
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        format!(
            "{} {} {}",
            self.day,
            MONTHS[(self.month.clamp(1, 12) - 1) as usize],
            self.year
        )
    }
}
