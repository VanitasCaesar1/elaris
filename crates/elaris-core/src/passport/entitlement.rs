// SPDX-License-Identifier: GPL-3.0-only

//! Signed entitlements: the only way an exclusive stamp counts.
//!
//! Elaris is open source, so local Passport data is not a security boundary: anyone can edit their
//! own file or build to show any stamp, and that is accepted. What matters is that only official
//! grants reach an Elaris account. An Elaris stamp authority signs an entitlement with Ed25519,
//! bound to one Passport, and the browser checks it against the authority keys it trusts. The
//! browser never holds a signing key, and the account service validates entitlements again itself.
//!
//! Format 1 binds an entitlement to the Passport's identifier. Proof of possession (an ownership
//! key) is added by a later format, when stamp redemption needs it.

use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

use super::stamps::{self, StampDefinition};
use super::{PassportId, hex};

/// The entitlement format this Elaris reads.
pub const FORMAT_VERSION: u32 = 1;
/// Prefixes every signed payload, so a signature over anything else can't pass for an entitlement.
const DOMAIN: &[u8] = b"elaris-passport-entitlement\0";
/// The longest identifier field, in bytes.
const FIELD_LIMIT: usize = 256;

/// A stamp authority's public key the browser trusts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrustedKey {
    pub issuer: &'static str,
    /// Names the key, so keys can be rotated: a new key is added, an old one removed.
    pub key_id: &'static str,
    pub public_key: [u8; 32],
}

/// The production stamp authority's keys. None are provisioned yet, so every exclusive stamp fails
/// verification until a release adds them. Development and test keys must never be listed here.
pub static PRODUCTION_KEYS: &[TrustedKey] = &[];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entitlement {
    pub version: u32,
    /// Unique per entitlement, for deduplication and future revocation.
    pub id: String,
    pub stamp: String,
    pub passport: PassportId,
    /// When the authority issued it, in seconds since the Unix epoch.
    pub issued_at: u64,
    pub key_id: String,
    pub issuer: String,
    #[serde(with = "hex")]
    pub signature: [u8; 64],
}

/// Why an entitlement doesn't verify.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntitlementError {
    UnsupportedVersion,
    /// An identifier field is empty or too long.
    InvalidEncoding,
    UnknownStamp,
    /// The stamp is issued by the browser, not by entitlement.
    NotExclusive,
    UntrustedIssuer,
    UnknownKey,
    WrongPassport,
    BadSignature,
}

impl std::fmt::Display for EntitlementError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::UnsupportedVersion => "unsupported entitlement format",
            Self::InvalidEncoding => "malformed entitlement",
            Self::UnknownStamp => "unknown stamp",
            Self::NotExclusive => "stamp is not issued by entitlement",
            Self::UntrustedIssuer => "untrusted issuer",
            Self::UnknownKey => "unknown signing key",
            Self::WrongPassport => "issued to another Passport",
            Self::BadSignature => "invalid signature",
        })
    }
}

impl Entitlement {
    /// The bytes the authority signs: a domain prefix, then every field in a fixed order, strings
    /// as a big-endian `u32` byte length and their UTF-8, numbers big-endian. Each field has exactly
    /// one encoding, so two different entitlements never sign the same bytes.
    pub fn signed_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(256);
        out.extend_from_slice(DOMAIN);
        out.extend_from_slice(&self.version.to_be_bytes());
        for field in [&self.id, &self.stamp, self.passport.as_str()] {
            push_field(&mut out, field);
        }
        out.extend_from_slice(&self.issued_at.to_be_bytes());
        push_field(&mut out, &self.key_id);
        push_field(&mut out, &self.issuer);
        out
    }

    /// Checks the entitlement for the Passport `passport` against the authority keys in `trust`,
    /// and returns the stamp it grants.
    pub fn verify(
        &self,
        passport: &PassportId,
        trust: &[TrustedKey],
    ) -> Result<&'static StampDefinition, EntitlementError> {
        if self.version != FORMAT_VERSION {
            return Err(EntitlementError::UnsupportedVersion);
        }
        if [&self.id, &self.stamp, &self.key_id, &self.issuer]
            .iter()
            .any(|field| field.is_empty() || field.len() > FIELD_LIMIT)
        {
            return Err(EntitlementError::InvalidEncoding);
        }
        let stamp = stamps::find(&self.stamp).ok_or(EntitlementError::UnknownStamp)?;
        if !stamp.exclusive() {
            return Err(EntitlementError::NotExclusive);
        }
        if !trust.iter().any(|key| key.issuer == self.issuer) {
            return Err(EntitlementError::UntrustedIssuer);
        }
        let key = trust
            .iter()
            .find(|key| key.issuer == self.issuer && key.key_id == self.key_id)
            .ok_or(EntitlementError::UnknownKey)?;
        if &self.passport != passport {
            return Err(EntitlementError::WrongPassport);
        }
        let verifying =
            VerifyingKey::from_bytes(&key.public_key).map_err(|_| EntitlementError::UnknownKey)?;
        verifying
            .verify_strict(
                &self.signed_payload(),
                &Signature::from_bytes(&self.signature),
            )
            .map_err(|_| EntitlementError::BadSignature)?;
        Ok(stamp)
    }
}

fn push_field(out: &mut Vec<u8>, field: &str) {
    let length = u32::try_from(field.len()).expect("fields are length-checked");
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(field.as_bytes());
}
