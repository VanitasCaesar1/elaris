// SPDX-License-Identifier: GPL-3.0-only

//! What a future Elaris account (authenticated by Clerk) may take from a local Passport. Nothing here
//! talks to a network.
//!
//! The account service is the authority for account-owned stamps: it grants them server side and
//! the browser fetches them, rather than merging client collections. Linking a Passport therefore
//! carries only preferences, the unverified creation date, and signed entitlements as candidates
//! the server must validate itself (signature, ownership, duplicate redemption). Local stamp records
//! are never carried, so they can't become official account stamps.
//!
//! See `docs/passport.md` for the full contract.

use serde::{Deserialize, Serialize};

use super::{Appearance, Entitlement, Origin, Passport, PassportId};

/// The account a Passport is linked to. Absent until someone links one; a local Passport works
/// without one indefinitely.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountLink {
    /// The stable Clerk user ID. Never an email address.
    pub user_id: String,
    /// Seconds since the Unix epoch.
    pub linked_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// The Passport is already linked to another account.
    AlreadyLinked,
}

/// What a Passport offers an account when it is linked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountImport {
    pub passport: PassportId,
    pub display_name: Option<String>,
    pub appearance: Appearance,
    /// Unverified: from this device's clock.
    pub created: Origin,
    /// Candidates only. The server checks each one before granting anything.
    pub entitlements: Vec<Entitlement>,
}

impl Passport {
    /// Records the account the Passport is linked to, keeping its identifier and creation record.
    /// Linking the same account again changes nothing. Reports whether it changed.
    pub fn link_account(&mut self, user_id: &str, now: u64) -> Result<bool, LinkError> {
        match &self.account {
            Some(link) if link.user_id == user_id => Ok(false),
            Some(_) => Err(LinkError::AlreadyLinked),
            None => {
                self.account = Some(AccountLink {
                    user_id: user_id.to_owned(),
                    linked_at: now,
                });
                Ok(true)
            }
        }
    }

    /// What linking this Passport to an account may send: never its local stamps.
    pub fn account_import(&self) -> AccountImport {
        AccountImport {
            passport: self.id.clone(),
            display_name: self.display_name.clone(),
            appearance: self.appearance,
            created: self.created.clone(),
            entitlements: self.entitlements.clone(),
        }
    }
}
