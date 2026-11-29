// SPDX-License-Identifier: GPL-3.0-only

//! The contract a future Elaris account integration builds on: linking a Passport to an account
//! and merging the copy another device holds. Nothing here talks to a network; the integration
//! fetches and checks entitlements, then hands the results to these functions.
//!
//! See `docs/passport.md` for the rules in prose.

use serde::{Deserialize, Serialize};

use super::{EarnedStamp, Passport, stamps};

/// The account a Passport belongs to. Absent until someone signs in; a local Passport works
/// without one indefinitely.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountLink {
    /// The account service's identifier, opaque to Elaris.
    pub account_id: String,
    /// Seconds since the Unix epoch.
    pub linked_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeError {
    /// The two Passports belong to different accounts.
    DifferentAccounts,
}

impl Passport {
    /// Links the Passport to an account, keeping its identifier and creation record. Linking to the
    /// account it already has changes nothing.
    pub fn link_account(&mut self, account_id: &str, now: u64) -> Result<bool, MergeError> {
        match &self.account {
            Some(link) if link.account_id == account_id => Ok(false),
            Some(_) => Err(MergeError::DifferentAccounts),
            None => {
                self.account = Some(AccountLink {
                    account_id: account_id.to_owned(),
                    linked_at: now,
                });
                Ok(true)
            }
        }
    }

    /// Merges `other`, the same owner's Passport from another device or the account, into this one.
    ///
    /// - Identity: the older Passport's identifier and creation record win, so the original
    ///   survives whichever device merges. Ties go to the smaller identifier.
    /// - Stamps: the union, each once. A restricted stamp is taken only if `verify` accepts its
    ///   entitlement; of two copies, a verified one wins, then the earlier award.
    /// - Name and appearance: the most recently changed side wins.
    /// - Account: the link either side has; two different accounts refuse the merge.
    ///
    /// Merging is idempotent, and gives the same Passport whichever side merges into which.
    pub fn merge(
        &mut self,
        other: &Passport,
        verify: impl Fn(&EarnedStamp) -> bool,
    ) -> Result<(), MergeError> {
        let account = match (&self.account, &other.account) {
            (Some(mine), Some(theirs)) if mine.account_id != theirs.account_id => {
                return Err(MergeError::DifferentAccounts);
            }
            (Some(mine), Some(theirs)) => Some(if theirs.linked_at < mine.linked_at {
                theirs.clone()
            } else {
                mine.clone()
            }),
            (mine, theirs) => mine.clone().or_else(|| theirs.clone()),
        };
        if (other.modified, &self.id) > (self.modified, &other.id) {
            self.display_name = other.display_name.clone();
            self.appearance = other.appearance;
            self.modified = other.modified;
        }
        if (other.created.at, &other.id) < (self.created.at, &self.id) {
            self.id = other.id.clone();
            self.created = other.created.clone();
        }
        let trusted = |stamp: &EarnedStamp| {
            let restricted = stamps::find(&stamp.id).is_some_and(|stamp| stamp.restricted());
            !restricted || (stamp.entitlement.is_some() && verify(stamp))
        };
        let mut merged: Vec<EarnedStamp> = Vec::new();
        for stamp in self.stamps.iter().chain(&other.stamps) {
            if !trusted(stamp) {
                continue;
            }
            match merged.iter_mut().find(|held| held.id == stamp.id) {
                Some(held) if preferred(stamp, held) => *held = stamp.clone(),
                Some(_) => {}
                None => merged.push(stamp.clone()),
            }
        }
        merged.sort_by(|a, b| (a.awarded, &a.id).cmp(&(b.awarded, &b.id)));
        self.stamps = merged;
        self.account = account;
        Ok(())
    }
}

/// Whether `candidate` should replace `held`: verified beats unverified, then earlier beats later.
fn preferred(candidate: &EarnedStamp, held: &EarnedStamp) -> bool {
    let rank = |stamp: &EarnedStamp| (stamp.entitlement.is_none(), stamp.awarded);
    rank(candidate) < rank(held)
}
