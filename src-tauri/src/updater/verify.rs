//! Pure verification for desktop updates: parses `keys/desktop-release.pem` (SPKI), checks
//! pure ML-DSA-65 signatures (empty context), verifies the exact statement format
//! (`hermitbox-desktop release\n<version>\n<target>\n<sha512>\n`), validates SHA-512 hex digests,
//! compares semantic versions, and enforces download URL origins. Not for network I/O or
//! installing files.
use crate::updater::UpdateError;
use ml_dsa::{EncodedSignature, MlDsa65, Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use spki::DecodePublicKey;
use url::{Host, Url};

/// First line of every signed desktop release statement (`scripts/publish.sh`).
pub const STATEMENT_HEADER: &str = "hermitbox-desktop release";

/// Release update channel selectable by the user.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Nightly,
}

impl UpdateChannel {
    /// Default channel implied by a running build version before explicit user preference exists.
    pub fn default_for_version(version: &str) -> Self {
        if version.contains("-nightly.") {
            Self::Nightly
        } else {
            Self::Stable
        }
    }
}

/// Expected byte length of an ML-DSA-65 signature, from the `ml-dsa` parameter set (FIPS 204).
pub fn signature_len() -> usize {
    EncodedSignature::<MlDsa65>::default().len()
}

/// Expected hex length of a SHA-512 digest, from `sha2::Sha512`.
pub fn sha512_hex_len() -> usize {
    <Sha512 as Digest>::output_size() * 2
}

/// The exact bytes signed for a release package (`scripts/publish.sh`).
pub fn expected_statement(version: &str, target: &str, sha512: &str) -> String {
    format!("{STATEMENT_HEADER}\n{version}\n{target}\n{sha512}\n")
}

/// Parses an ML-DSA-65 SubjectPublicKeyInfo PEM public key.
pub fn parse_public_key(pem: &str) -> Result<VerifyingKey<MlDsa65>, UpdateError> {
    VerifyingKey::<MlDsa65>::from_public_key_pem(pem)
        .map_err(|e| UpdateError::InvalidKey(e.to_string()))
}

/// Validates that `digest` is a 128-character hexadecimal SHA-512 string and normalises it to
/// lowercase.
pub fn normalize_sha512(target: &str, digest: &str) -> Result<String, UpdateError> {
    let want = sha512_hex_len();
    if digest.len() != want || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(UpdateError::InvalidManifest(format!(
            "{target}: sha512 must be {want} hex characters, got {:?}",
            digest
        )));
    }
    Ok(digest.to_ascii_lowercase())
}

/// Verifies `signature` over `statement` against `public_key_pem` (pure ML-DSA-65, empty context),
/// and checks that `statement` names exactly `version`, `target`, and `sha512`.
pub fn verify_statement(
    public_key_pem: &str,
    statement: &[u8],
    signature: &[u8],
    version: &str,
    target: &str,
    sha512: &str,
) -> Result<(), UpdateError> {
    let key = parse_public_key(public_key_pem)?;
    let want_len = signature_len();
    if signature.len() != want_len {
        return Err(UpdateError::InvalidSignatureLength {
            target: target.into(),
            got: signature.len(),
            want: want_len,
        });
    }
    let sig =
        Signature::<MlDsa65>::try_from(signature).map_err(|_| UpdateError::SignatureInvalid {
            target: target.into(),
        })?;
    if !key.verify_with_context(statement, &[], &sig) {
        return Err(UpdateError::SignatureInvalid {
            target: target.into(),
        });
    }
    let expected = expected_statement(version, target, sha512);
    if statement != expected.as_bytes() {
        return Err(UpdateError::StatementMismatch {
            target: target.into(),
            expected,
            got: String::from_utf8_lossy(statement).into_owned(),
        });
    }
    Ok(())
}

/// Returns `true` when `candidate` is strictly newer than `current` under semantic versioning.
pub fn is_newer(current: &str, candidate: &str) -> Result<bool, UpdateError> {
    let cur = Version::parse(current).map_err(|e| UpdateError::InvalidVersion {
        what: "installed version",
        value: current.into(),
        reason: e.to_string(),
    })?;
    let cand = Version::parse(candidate).map_err(|e| UpdateError::InvalidVersion {
        what: "feed version",
        value: candidate.into(),
        reason: e.to_string(),
    })?;
    Ok(cand > cur)
}

/// Returns `true` when `candidate` should be offered when installing from `channel`.
/// On `Stable`, prereleases are refused and switching back from a nightly pre-release allows the
/// immediately preceding stable patch (or newer) while rejecting ancient rollback replays.
pub fn is_eligible(
    current: &str,
    candidate: &str,
    channel: UpdateChannel,
) -> Result<bool, UpdateError> {
    let cur = Version::parse(current).map_err(|e| UpdateError::InvalidVersion {
        what: "installed version",
        value: current.into(),
        reason: e.to_string(),
    })?;
    let cand = Version::parse(candidate).map_err(|e| UpdateError::InvalidVersion {
        what: "feed version",
        value: candidate.into(),
        reason: e.to_string(),
    })?;
    match channel {
        UpdateChannel::Stable => {
            if !cand.pre.is_empty() {
                return Ok(false);
            }
            if cur.pre.is_empty() {
                return Ok(cand > cur);
            }
            Ok(cand > cur
                || (cand.major == cur.major
                    && cand.minor == cur.minor
                    && cand.patch.saturating_add(1) >= cur.patch))
        }
        UpdateChannel::Nightly => Ok(cand > cur),
    }
}

/// Whether `url` points to this machine's loopback interface (the only place plain HTTP is
/// permitted, for tests).
pub fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Validates that `feed` uses HTTPS (or HTTP on loopback for tests).
pub fn check_feed_url(feed: &str) -> Result<Url, UpdateError> {
    let parsed = Url::parse(feed)
        .map_err(|e| UpdateError::InvalidManifest(format!("invalid feed URL {feed}: {e}")))?;
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if is_loopback(&parsed) => Ok(parsed),
        _ => Err(UpdateError::InsecureScheme { url: feed.into() }),
    }
}

/// Validates that a package, statement, or signature URL shares `feed`'s exact origin and scheme.
pub fn check_same_origin(feed: &Url, candidate: &str) -> Result<Url, UpdateError> {
    let parsed = Url::parse(candidate).map_err(|e| {
        UpdateError::InvalidManifest(format!("invalid download URL {candidate}: {e}"))
    })?;
    if parsed.origin() != feed.origin() {
        return Err(UpdateError::OriginRefused {
            url: candidate.into(),
            expected: feed.origin().ascii_serialization(),
        });
    }
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if is_loopback(&parsed) => Ok(parsed),
        _ => Err(UpdateError::InsecureScheme {
            url: candidate.into(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::RELEASE_KEY_PEM;
    use ml_dsa::{Keypair, Seed, SigningKey};
    use spki::EncodePublicKey;

    // Inline LF bytes rather than include_bytes! of a text file so Windows git autocrlf never
    // turns LF into CRLF and breaks the signature over the published 0.1.3 statement.
    const REAL_SHA512: &str = "22af28676102603c8e12fb0beed54c1363bb7bc1551dac6df9cd3f40256b0cc0c35880c5b4d92a91b9ee6131e3303e56047d4fa2189fa5750f59b45ced5d5cd8";
    const REAL_STATEMENT: &[u8] = b"hermitbox-desktop release\n0.1.3\nlinux-x86_64-appimage\n22af28676102603c8e12fb0beed54c1363bb7bc1551dac6df9cd3f40256b0cc0c35880c5b4d92a91b9ee6131e3303e56047d4fa2189fa5750f59b45ced5d5cd8\n";
    const REAL_SIG: &[u8] = include_bytes!("fixtures/0.1.3-appimage.statement.sig");

    #[test]
    fn committed_release_key_verifies_real_published_statement() {
        verify_statement(
            RELEASE_KEY_PEM,
            REAL_STATEMENT,
            REAL_SIG,
            "0.1.3",
            "linux-x86_64-appimage",
            REAL_SHA512,
        )
        .expect("real 0.1.3 statement from dl.hbx.sh must verify against keys/desktop-release.pem");
    }

    #[test]
    fn flipped_signature_bit_is_refused() {
        let mut bad = REAL_SIG.to_vec();
        bad[0] ^= 0x01;
        let err = verify_statement(
            RELEASE_KEY_PEM,
            REAL_STATEMENT,
            &bad,
            "0.1.3",
            "linux-x86_64-appimage",
            REAL_SHA512,
        )
        .unwrap_err();
        assert!(matches!(err, UpdateError::SignatureInvalid { .. }));
    }

    #[test]
    fn wrong_key_is_refused() {
        let sk = SigningKey::<MlDsa65>::from_seed(&Seed::from([7u8; 32]));
        let other_pem = sk
            .verifying_key()
            .to_public_key_pem(spki::der::pem::LineEnding::LF)
            .unwrap();
        let err = verify_statement(
            &other_pem,
            REAL_STATEMENT,
            REAL_SIG,
            "0.1.3",
            "linux-x86_64-appimage",
            REAL_SHA512,
        )
        .unwrap_err();
        assert!(matches!(err, UpdateError::SignatureInvalid { .. }));
    }

    #[test]
    fn statement_with_wrong_version_target_or_digest_is_refused() {
        let err = verify_statement(
            RELEASE_KEY_PEM,
            REAL_STATEMENT,
            REAL_SIG,
            "0.1.4",
            "linux-x86_64-appimage",
            REAL_SHA512,
        )
        .unwrap_err();
        assert!(matches!(err, UpdateError::StatementMismatch { .. }));

        let err = verify_statement(
            RELEASE_KEY_PEM,
            REAL_STATEMENT,
            REAL_SIG,
            "0.1.3",
            "macos-aarch64-dmg",
            REAL_SHA512,
        )
        .unwrap_err();
        assert!(matches!(err, UpdateError::StatementMismatch { .. }));

        let other_sha = "0".repeat(128);
        let err = verify_statement(
            RELEASE_KEY_PEM,
            REAL_STATEMENT,
            REAL_SIG,
            "0.1.3",
            "linux-x86_64-appimage",
            &other_sha,
        )
        .unwrap_err();
        assert!(matches!(err, UpdateError::StatementMismatch { .. }));
    }

    #[test]
    fn truncated_signature_is_refused() {
        let err = verify_statement(
            RELEASE_KEY_PEM,
            REAL_STATEMENT,
            &REAL_SIG[..100],
            "0.1.3",
            "linux-x86_64-appimage",
            REAL_SHA512,
        )
        .unwrap_err();
        assert!(matches!(err, UpdateError::InvalidSignatureLength { .. }));
    }

    #[test]
    fn semver_comparison_rejects_equal_and_older() {
        assert!(is_newer("0.1.3", "0.1.4").unwrap());
        assert!(is_newer("0.1.3", "0.2.0").unwrap());
        assert!(is_newer("0.1.3", "1.0.0").unwrap());
        assert!(!is_newer("0.1.3", "0.1.3").unwrap());
        assert!(!is_newer("0.1.3", "0.1.2").unwrap());
        assert!(is_newer("0.1.3", "not-a-version").is_err());
    }

    #[test]
    fn channel_eligibility_enforces_stable_opt_in_and_safe_rollback() {
        // Stable ignores prereleases and older versions.
        assert!(!is_eligible("0.1.7", "0.1.8-nightly.20261208.1", UpdateChannel::Stable).unwrap());
        assert!(is_eligible("0.1.7", "0.1.8", UpdateChannel::Stable).unwrap());
        assert!(!is_eligible("0.1.7", "0.1.6", UpdateChannel::Stable).unwrap());

        // Nightly advances along nightlies and takes newer stable builds.
        assert!(is_eligible("0.1.7", "0.1.8-nightly.20261208.1", UpdateChannel::Nightly).unwrap());
        assert!(
            is_eligible(
                "0.1.8-nightly.20261208.1",
                "0.1.8-nightly.20261208.2",
                UpdateChannel::Nightly,
            )
            .unwrap()
        );
        assert!(
            !is_eligible(
                "0.1.8-nightly.20261208.2",
                "0.1.8-nightly.20261208.1",
                UpdateChannel::Nightly,
            )
            .unwrap()
        );
        assert!(is_eligible("0.1.8-nightly.20261208.2", "0.1.8", UpdateChannel::Nightly).unwrap());

        // Switching from nightly back to stable permits current stable patch (N - 1) but not older.
        assert!(is_eligible("0.1.8-nightly.20261208.2", "0.1.7", UpdateChannel::Stable).unwrap());
        assert!(!is_eligible("0.1.8-nightly.20261208.2", "0.1.6", UpdateChannel::Stable).unwrap());
        assert!(!is_eligible("0.1.8-nightly.20261208.2", "0.1.0", UpdateChannel::Stable).unwrap());

        assert_eq!(
            UpdateChannel::default_for_version("0.1.7"),
            UpdateChannel::Stable
        );
        assert_eq!(
            UpdateChannel::default_for_version("0.1.8-nightly.20261208.1"),
            UpdateChannel::Nightly
        );
    }

    #[test]
    fn origin_and_scheme_checks_refuse_off_origin_and_plain_http() {
        let feed = check_feed_url("https://dl.hbx.sh/desktop/downloads.json").unwrap();
        assert!(
            check_same_origin(
                &feed,
                "https://dl.hbx.sh/desktop/0.2.0/Hermitbox-0.2.0-x86_64.AppImage"
            )
            .is_ok()
        );
        assert!(matches!(
            check_same_origin(&feed, "https://evil.example/a.AppImage"),
            Err(UpdateError::OriginRefused { .. })
        ));
        assert!(matches!(
            check_same_origin(&feed, "http://dl.hbx.sh/desktop/0.2.0/a.AppImage"),
            Err(UpdateError::OriginRefused { .. })
        ));
        assert!(matches!(
            check_feed_url("http://dl.hbx.sh/desktop/downloads.json"),
            Err(UpdateError::InsecureScheme { .. })
        ));
        assert!(check_feed_url("http://127.0.0.1:8080/desktop/downloads.json").is_ok());
    }
}
