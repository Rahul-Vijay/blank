//! Finding, downloading and putting in place a newer Blank.
//!
//! Nothing here uses GPUI: the window runs these blocking calls off its thread.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};

pub mod download;
pub mod install;
pub mod list;

pub use download::{CheckedDownload, DownloadError, download, updates_folder};
pub use install::{Install, InstallError, SelfUpdate, can_update_self, install};
pub use list::{
    CheckOutcome, UpdateOffer, check_for_update, check_for_update_with_key, is_newer_than_current,
    list_address, offer_from_list,
};
pub use semver::Version;

/// Blank's public key for the updates list, in base64.
pub const PUBLIC_KEY: &str = "XsDaeEPN46OV0h8ImZH133Or2KXw1C2CXh0Qf5yUU7U=";

/// Whether `signature` is a good Ed25519 signature of `message` under `public_key`.
///
/// The public key and signature are base64 text; surrounding white space is ignored.
pub fn verify_signature(public_key: &str, message: &[u8], signature: &str) -> bool {
    let Ok(key) = STANDARD.decode(public_key.trim()) else {
        return false;
    };
    let Ok(key) = <[u8; 32]>::try_from(key) else {
        return false;
    };
    let Ok(verifying_key) = VerifyingKey::from_bytes(&key) else {
        return false;
    };
    let Ok(signature) = STANDARD.decode(signature.trim()) else {
        return false;
    };
    let Ok(signature) = <[u8; 64]>::try_from(signature) else {
        return false;
    };
    verifying_key
        .verify_strict(message, &Signature::from_bytes(&signature))
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_a_known_signature_and_refuses_changed_bytes() {
        let signature = "WhwUS8EYJx3LBI5vnMm0iUpM/gNF2NB7iLE80NwXDp7PglelPs+IHzIJiWLTGiSJMDERoec+eEZoYFRS2+oSDA==";
        assert!(verify_signature(PUBLIC_KEY, b"hello", signature));
        assert!(!verify_signature(PUBLIC_KEY, b"hellp", signature));
        let mut changed = signature.as_bytes().to_vec();
        changed[0] = b'X';
        let changed = std::str::from_utf8(&changed).unwrap();
        assert!(!verify_signature(PUBLIC_KEY, b"hello", changed));
    }
}
