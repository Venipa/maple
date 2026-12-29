use anyhow::{Context as _, Result};
use base64::Engine as _;

/// The checksums of a release after their signature was checked. Whatever goes in is compared
/// with these and with nothing else.
pub(super) struct Listed(String);

impl Listed {
    /// Takes `sums` only when `signature` signs them under `key`, see [`verify`].
    pub fn check(sums: Vec<u8>, signature: &[u8], key: &str) -> Result<Self> {
        verify(&sums, signature, key)?;
        let sums = String::from_utf8(sums).context("the checksums are not text")?;
        Ok(Self(sums))
    }

    /// The names it lists, each with its checksum.
    fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .lines()
            .filter_map(|line| line.split_once(char::is_whitespace))
            .map(|(sum, name)| (name.trim(), sum.trim()))
    }

    /// The lowercase checksum of the release file `name`.
    pub fn sum(&self, name: &str) -> Result<String> {
        self.entries()
            .find(|(listed, _)| *listed == name)
            .map(|(_, sum)| sum.to_ascii_lowercase())
            .with_context(|| format!("the release lists no checksum for {name}"))
    }

    /// Fails unless `bytes` are the release file `name`.
    #[cfg(target_os = "windows")]
    pub fn matches(&self, name: &str, bytes: &[u8]) -> Result<()> {
        use sha2::{Digest as _, Sha256};
        anyhow::ensure!(
            hex(&Sha256::digest(bytes)) == self.sum(name)?,
            "{name} does not match its checksum"
        );
        Ok(())
    }

    /// The version whose program for `target` it lists, such as `1.6.0` for
    /// `maple-v1.6.0-windows-x64.exe`.
    #[cfg(target_os = "windows")]
    pub fn version(&self, target: &str) -> Option<&str> {
        self.entries().find_map(|(name, _)| {
            name.strip_prefix("maple-v")?
                .strip_suffix(".exe")?
                .strip_suffix(target)?
                .strip_suffix('-')
        })
    }
}

/// Writes a checksum the way the list does.
pub(super) fn hex(sum: &[u8]) -> String {
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Checks that `signature`, a raw 64-byte ed25519 signature, signs `sums` under `key`, the
/// base64 of a 32-byte public key.
fn verify(sums: &[u8], signature: &[u8], key: &str) -> Result<()> {
    let key = base64::engine::general_purpose::STANDARD
        .decode(key.trim())
        .context("the update key is not base64")?;
    anyhow::ensure!(key.len() == 32, "the update key is not 32 bytes");
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(sums, signature)
        .map_err(|_| anyhow::anyhow!("the checksums are not signed by maple"))
}

#[cfg(test)]
mod tests {
    use ring::signature::{Ed25519KeyPair, KeyPair as _};

    use super::*;

    #[test]
    fn only_checksums_signed_by_the_release_key_pass() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key = base64::engine::general_purpose::STANDARD.encode(pair.public_key());
        let sums = b"abc  Maple-Setup.exe\n";
        let signature = pair.sign(sums);

        assert!(verify(sums, signature.as_ref(), &key).is_ok());
        assert!(verify(b"abd  Maple-Setup.exe\n", signature.as_ref(), &key).is_err());
        assert!(verify(sums, &signature.as_ref()[..63], &key).is_err());

        let other = Ed25519KeyPair::from_seed_unchecked(&[8; 32]).unwrap();
        let other = base64::engine::general_purpose::STANDARD.encode(other.public_key());
        assert!(verify(sums, signature.as_ref(), &other).is_err());
    }
}
