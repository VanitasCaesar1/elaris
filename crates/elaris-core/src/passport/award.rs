// SPDX-License-Identifier: GPL-3.0-only

//! Which stamps this installation awards by itself.
//!
//! Only stamps that claim nothing beyond "this copy of Elaris was used then" are awarded here.
//! Restricted stamps (waitlist, founding and contributor) are never awarded from local facts such
//! as installation dates; they wait for a signed entitlement from an account.

use super::stamps::{self, Eligibility, StampDefinition};
use super::{AwardSource, Passport};

/// What the installation knows when it checks for stamps.
#[derive(Clone, Copy, Debug)]
pub struct Context<'a> {
    /// This build's version, such as `0.1.0-alpha.2`.
    pub app_version: &'a str,
    /// Seconds since the Unix epoch.
    pub now: u64,
}

impl StampDefinition {
    /// Whether this installation may award the stamp by itself now.
    pub fn locally_eligible(&self, context: &Context) -> bool {
        if self.restricted() {
            return false;
        }
        match self.eligibility {
            Eligibility::Prerelease(tag) => prerelease(context.app_version) == Some(tag),
            Eligibility::During => self
                .window
                .is_some_and(|window| window.contains(context.now)),
            Eligibility::Granted => false,
        }
    }
}

/// The pre-release tag of a version, without its number: `alpha` for `0.1.0-alpha.2`.
pub fn prerelease(version: &str) -> Option<&str> {
    let (_, tag) = version.split_once('-')?;
    let tag = tag.split(['.', '+']).next()?;
    (!tag.is_empty()).then_some(tag)
}

impl Passport {
    /// Awards every stamp the installation is eligible for that the Passport lacks, and returns
    /// their ids. Running it again awards nothing new.
    pub fn award_eligible(&mut self, context: &Context) -> Vec<&'static str> {
        stamps::CATALOGUE
            .iter()
            .filter(|stamp| stamp.locally_eligible(context))
            .filter(|stamp| self.award(stamp.id, AwardSource::Local, None, context.now) == Ok(true))
            .map(|stamp| stamp.id)
            .collect()
    }
}
