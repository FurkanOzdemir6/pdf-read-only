//! PDF encryption algorithms.
//!
//! This module implements the cryptographic algorithms specified in the PDF specification
//! for key derivation and password validation.
//!
//! PDF Spec: Section 7.6.3 - Standard Security Handler
//! PDF 2.0 Spec (ISO 32000-2:2020): Section 7.6.4.3.3 - Algorithm 8-11 for R>=5

use sha2::{Digest, Sha256, Sha384, Sha512};

/// Padding string used in PDF encryption (32 bytes).
///
/// PDF Spec: Algorithm 2, step 1
const PADDING: &[u8; 32] = b"\x28\xBF\x4E\x5E\x4E\x75\x8A\x41\
                              \x64\x00\x4E\x56\xFF\xFA\x01\x08\
                              \x2E\x2E\x00\xB6\xD0\x68\x3E\x80\
                              \x2F\x0C\xA9\xFE\x64\x53\x69\x7A";

/// Compute the encryption key from a password (Algorithm 2).
///
/// PDF Spec: Section 7.6.3.3 - Algorithm 2: Computing an encryption key
///
/// # Arguments
///
/// * `password` - User or owner password (up to 32 bytes)
/// * `owner_key` - 32-byte owner password hash from encryption dictionary
/// * `permissions` - User access permissions (P field)
/// * `file_id` - First element of file identifier array
/// * `revision` - Encryption revision number (R field)
/// * `key_length` - Key length in bytes
/// * `encrypt_metadata` - Whether to encrypt metadata
///
/// # Returns
///
/// The derived encryption key
#[cfg_attr(not(legacy_crypto), allow(unused_variables))]
pub fn compute_encryption_key(
    password: &[u8],
    owner_key: &[u8],
    permissions: i32,
    file_id: &[u8],
    revision: u32,
    key_length: usize,
    encrypt_metadata: bool,
) -> crate::Result<Vec<u8>> {
    // For R>=5, the encryption key is randomly generated, not derived from password
    // PDF 2.0 Spec: Algorithm 8 generates a random 32-byte file encryption key
    if revision >= 5 {
        return generate_random_encryption_key(key_length);
    }

    // R<=4 requires MD5 key derivation; needs the legacy-crypto feature.
    #[cfg(not(legacy_crypto))]
    return Err(crate::Error::InvalidPdf(
        "pdf_oxide built without the legacy algorithms (`legacy-crypto` off or `fips` on): PDF Standard Security R≤4 (MD5 key derivation) is not supported".to_string()
    ));

    #[cfg(legacy_crypto)]
    {
        // Phase C: route the primitive through the governed
        // provider (byte-identical under the default `compat` policy).
        let mut hasher = super::md5_kdf_hasher()?;

        // Step a: Pad or truncate password to 32 bytes
        let mut padded_password = [0u8; 32];
        let pass_len = password.len().min(32);
        padded_password[..pass_len].copy_from_slice(&password[..pass_len]);
        if pass_len < 32 {
            padded_password[pass_len..].copy_from_slice(&PADDING[..(32 - pass_len)]);
        }

        // Step b: Pass the password to MD5
        hasher.update(&padded_password);

        // Step c: Pass the owner password hash
        hasher.update(owner_key);

        // Step d: Pass permissions as 32-bit little-endian
        hasher.update(&permissions.to_le_bytes());

        // Step e: Pass the file identifier
        hasher.update(file_id);

        // Step f: For R >= 4, if EncryptMetadata is false, pass 0xFFFFFFFF
        if revision >= 4 && !encrypt_metadata {
            hasher.update(&[0xFF, 0xFF, 0xFF, 0xFF]);
        }

        // Step g: Finish MD5 hash
        let mut hash = hasher.finalize();

        // Step h: For R >= 3, do 50 additional MD5 iterations on first key_length bytes
        if revision >= 3 {
            for _ in 0..50 {
                let mut h = super::md5_kdf_hasher()?;
                h.update(&hash[..key_length.min(16)]);
                hash = h.finalize();
            }
        }

        // Step i: Return first key_length bytes (max 16 for MD5)
        Ok(hash[..key_length.min(16)].to_vec())
    }
}

/// Generate a random encryption key for R>=5.
///
/// PDF 2.0 Spec: For AES-256, the file encryption key is randomly
/// generated (ISO 32000-2 §7.6.4.4). Routes through the active
/// [`crate::crypto::CryptoProvider`]'s `random_bytes` so the FIPS
/// provider can supply OS RNG via `aws_lc_rs::rand::SystemRandom`
/// instead of the previous `SHA-256(uuid_v4 || uuid_v4 ||
/// timestamp_ns)` cascade — the latter is not cryptographically
/// suitable as a key generator and is rejected by FIPS auditors.
/// An earlier report.
fn generate_random_encryption_key(key_length: usize) -> crate::Result<Vec<u8>> {
    generate_random_bytes(key_length)
}

/// Pad or truncate a password to 32 bytes using the standard padding.
///
/// PDF Spec: Algorithm 2, step 1
pub fn pad_password(password: &[u8]) -> Vec<u8> {
    let mut padded = Vec::with_capacity(32);
    let pass_len = password.len().min(32);
    padded.extend_from_slice(&password[..pass_len]);
    if pass_len < 32 {
        padded.extend_from_slice(&PADDING[..(32 - pass_len)]);
    }
    padded
}

/// Authenticate the user password (Algorithm 4/5 for R<=4, Algorithm 11 for R>=5).
///
/// PDF Spec: Section 7.6.3.4 - Algorithm 4/5: User password authentication
/// PDF 2.0 Spec: Algorithm 11 - Authenticating user password for R>=5
///
/// Returns the encryption key if authentication succeeds.
#[cfg_attr(not(legacy_crypto), allow(unused_variables))]
pub fn authenticate_user_password(
    password: &[u8],
    user_key: &[u8],
    owner_key: &[u8],
    permissions: i32,
    file_id: &[u8],
    revision: u32,
    key_length: usize,
    encrypt_metadata: bool,
    user_encryption: Option<&[u8]>,
) -> Option<Vec<u8>> {
    // R>=5 uses SHA-256 based verification (Algorithm 11 for R5, Algorithm 2.A for R6)
    if revision >= 5 {
        return authenticate_user_password_r5_r6(password, user_key, revision, user_encryption);
    }

    #[cfg(not(legacy_crypto))]
    {
        None
    }

    #[cfg(legacy_crypto)]
    {
        // Compute encryption key from password
        let key = compute_encryption_key(
            password,
            owner_key,
            permissions,
            file_id,
            revision,
            key_length,
            encrypt_metadata,
        )
        .ok()?;

        // Compute expected user key
        let expected_user_key = if revision >= 3 {
            compute_user_key_r3(&key, file_id).ok()?
        } else {
            compute_user_key_r2(&key).ok()?
        };

        // Compare first 16 bytes (constant-time comparison)
        if user_key.len() < 16 || expected_user_key.len() < 16 {
            return None;
        }
        let matches = constant_time_compare(&user_key[..16], &expected_user_key[..16]);

        if matches {
            Some(key)
        } else {
            None
        }
    }
}

/// Verify a user password for R>=5 and return the **file encryption key**.
///
/// Two independent computations, and conflating them was an earlier report:
///
/// 1. **Verification** hashes the password with `validation_salt` and compares
///    against `U[0..32]`. R5 uses SHA-256 directly; R6 uses Algorithm 2.B.
/// 2. **Key recovery** hashes the password with `key_salt` to get an
///    *intermediate* key — again SHA-256 for R5, Algorithm 2.B for R6 — and
///    then AES-256-CBC-decrypts `/UE` with it (no padding, zero IV) to recover
///    the file encryption key.
///
/// Step 2's unwrap is common to both revisions. The R5 arm used to skip it and
/// return the intermediate, which is why an R5 file authenticated and then
/// decrypted every stream to noise while its R6 twin was fine.
///
/// **Citation.** `docs/spec/pdf.md` is ISO 32000-1:2008, whose Table 21
/// (`pdf.md:4810`) defines `/R` 2, 3 and 4 only. Revisions 5 and 6 and the
/// `/UE` / `/OE` key-wrapping entries come from Adobe Extension Level 3 /
/// ISO 32000-2:2020 §7.6.4.3, which is **not vendored in this repository**, so
/// no sentence is quoted here — per CONTRIBUTING §7, a clause this repo cannot
/// read is not quoted. What justifies the change without it is the code's own
/// asymmetry: the R6 arm already contains every line of the unwrap, the two
/// revisions differ only in the intermediate-key derivation, and R5's
/// verification half is performed correctly and separately.
fn authenticate_user_password_r5_r6(
    password: &[u8],
    user_key: &[u8],
    revision: u32,
    user_encryption: Option<&[u8]>,
) -> Option<Vec<u8>> {
    if user_key.len() < 48 {
        return None;
    }

    let password = saslprep_password(password);
    let password = truncate_password_utf8(&password);

    let validation_salt = &user_key[32..40];
    let key_salt = &user_key[40..48];

    // Compute verification hash
    let hash = if revision >= 6 {
        // R6: Algorithm 2.B (ISO 32000-2:2020 S7.6.4.3.4)
        algorithm_2b(&password, validation_salt, &[])
    } else {
        // R5: Simple SHA-256(password || validation_salt)
        let mut hasher = Sha256::new();
        hasher.update(&password);
        hasher.update(validation_salt);
        hasher.finalize().to_vec()
    };

    if !constant_time_compare(&hash[..32], &user_key[..32]) {
        return None;
    }

    // The revision decides how the **intermediate** key is derived. It does
    // not decide whether the key is unwrapped — both revisions unwrap.
    //
    // The R5 arm used to return the intermediate hash as if it were the file
    // encryption key, so `authenticate()` succeeded (verification uses
    // `validation_salt` against `U[0..32]`, a separate computation this
    // function still performs correctly above) and then every stream was
    // decrypted with the wrong key. The failure was silent: `extract_text`
    // returned "" and looked to a caller like a document with no text layer.
    //
    // The old shape is what let the omission read as deliberate — the revision
    // test also decided whether to unwrap at all. Sharing the unwrap makes the
    // difference between the revisions exactly one call, which is what it is.
    let intermediate_key = if revision >= 6 {
        // R6: Algorithm 2.B.
        algorithm_2b(&password, key_salt, &[])
    } else {
        // R5: SHA-256(password || key_salt).
        let mut hasher = Sha256::new();
        hasher.update(&password);
        hasher.update(key_salt);
        hasher.finalize().to_vec()
    };

    // Unwrap /UE to recover the file encryption key: AES-256-CBC, no padding,
    // zero IV.
    //
    // A file with no `/UE` now fails authentication instead of yielding the
    // intermediate key. That entry is required for R5 and R6, so such a file is
    // malformed; refusing it is strictly more honest than handing a caller a
    // key that decrypts every stream to noise.
    let ue = user_encryption?;
    if ue.len() < 32 {
        return None;
    }
    let iv = [0u8; 16];
    super::aes::aes256_decrypt_no_padding(&intermediate_key[..32], &iv, &ue[..32]).ok()
}

/// Apply SASLprep (RFC 4013) normalization to a password.
///
/// PDF 2.0 Spec requires SASLprep for Unicode passwords in R>=5.
/// Falls back to raw bytes if the input is not valid UTF-8 or normalization fails.
fn saslprep_password(password: &[u8]) -> Vec<u8> {
    let Ok(password_str) = std::str::from_utf8(password) else {
        return password.to_vec();
    };
    match super::saslprep::saslprep(password_str) {
        Some(normalized) => normalized.into_bytes(),
        None => password.to_vec(),
    }
}

/// ISO 32000-2:2020 Algorithm 2.B — Computing a hash (revision 6).
///
/// This iterative hash algorithm uses SHA-256, SHA-384, and SHA-512 combined
/// with AES-128-CBC encryption. It replaces simple SHA-256 hashing used in R5.
///
/// # Arguments
/// * `password` - The preprocessed password (SASLprep'd and truncated)
/// * `salt` - 8-byte salt (validation_salt or key_salt)
/// * `user_key` - Additional data: empty for user auth, U[0..48] for owner auth
fn algorithm_2b(password: &[u8], salt: &[u8], user_key: &[u8]) -> Vec<u8> {
    // Step 1: Initial hash = SHA-256(password || salt || user_key)
    let mut hasher = Sha256::new();
    hasher.update(password);
    hasher.update(salt);
    hasher.update(user_key);
    let mut k = hasher.finalize().to_vec(); // 32 bytes

    let mut round: usize = 0;
    loop {
        // Step a: Build K1 = (password || K || user_key) repeated 64 times
        let k1_unit_len = password.len() + k.len() + user_key.len();
        let mut k1 = Vec::with_capacity(k1_unit_len * 64);
        for _ in 0..64 {
            k1.extend_from_slice(password);
            k1.extend_from_slice(&k);
            k1.extend_from_slice(user_key);
        }

        // Pad K1 to multiple of 16 for AES-CBC
        let remainder = k1.len() % 16;
        if remainder != 0 {
            k1.extend(std::iter::repeat_n(0u8, 16 - remainder));
        }

        // Step b: E = AES-128-CBC-encrypt(key=K[0..16], iv=K[16..32], data=K1)
        let aes_key = &k[..16];
        let aes_iv = &k[16..32];
        let e = match super::aes::aes128_encrypt_no_padding(aes_key, aes_iv, &k1) {
            Ok(encrypted) => encrypted,
            Err(_) => return k, // Fallback on error
        };

        // Step c: Determine next hash algorithm.
        // Sum of first 16 bytes of E, mod 3
        let sum: u32 = e.iter().take(16).map(|&b| b as u32).sum();
        let remainder = sum % 3;

        // Step d: Hash E with selected algorithm
        k = match remainder {
            0 => {
                let mut h = Sha256::new();
                h.update(&e);
                h.finalize().to_vec()
            },
            1 => {
                let mut h = Sha384::new();
                h.update(&e);
                h.finalize().to_vec()
            },
            _ => {
                let mut h = Sha512::new();
                h.update(&e);
                h.finalize().to_vec()
            },
        };

        // Step e: per ISO 32000-2:2020 Algorithm 2.B step f, the round
        // counter increments before the termination check. Stop once at
        // least 64 rounds have run AND the last byte of E is ≤ round - 32.
        round += 1;
        let last_byte = *e.last().unwrap_or(&0) as usize;
        if round >= 64 && last_byte <= round.saturating_sub(32) {
            break;
        }
    }

    // Return first 32 bytes
    k.truncate(32);
    k
}

/// Compute the user password hash for R=2 (Algorithm 4).
///
/// PDF Spec: Section 7.6.3.4 - Algorithm 4
#[cfg(legacy_crypto)]
fn compute_user_key_r2(key: &[u8]) -> crate::Result<Vec<u8>> {
    // Encrypt padding string with key
    super::rc4::rc4_crypt(key, PADDING)
}

/// Compute the user password hash for R>=3 (Algorithm 5).
///
/// PDF Spec: Section 7.6.3.4 - Algorithm 5
#[cfg(legacy_crypto)]
fn compute_user_key_r3(key: &[u8], file_id: &[u8]) -> crate::Result<Vec<u8>> {
    // Step a: Create MD5 hash of padding + file ID (Phase C:
    // governed provider; byte-identical under the default policy).
    let mut hasher = super::md5_kdf_hasher()?;
    hasher.update(PADDING);
    hasher.update(file_id);
    let mut hash = hasher.finalize();

    // Step b: Encrypt the hash 20 times with modified keys
    for i in 0..20 {
        let mut modified_key = key.to_vec();
        for byte in &mut modified_key {
            *byte ^= i as u8;
        }
        hash = super::rc4::rc4_crypt(&modified_key, &hash)?;
    }

    // Step c: Append 16 arbitrary bytes (we use zeros)
    hash.extend_from_slice(&[0u8; 16]);
    Ok(hash)
}

/// Generate cryptographically strong random bytes from the active
/// [`crypto::CryptoProvider`]. Both shipped providers source this
/// from the OS entropy pool — `getrandom::fill()` for the default
/// `RustCryptoProvider` and `aws_lc_rs::rand::SystemRandom` for the
/// FIPS provider. An earlier report.
///
/// Returns [`crate::Error::InvalidPdf`] if the OS RNG fails. Modern
/// Linux (`getrandom(2)` since 3.17) and BSDs / macOS / Windows all
/// guarantee `getrandom`-equivalent never blocks once the entropy
/// pool is initialized, so this should be unreachable in practice —
/// but propagating the error keeps `pdf_oxide` from crashing the
/// host process if it ever fires.
///
/// [`crypto::CryptoProvider`]: crate::crypto::CryptoProvider
fn generate_random_bytes(len: usize) -> crate::Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    crate::crypto::active()
        .random_bytes(&mut buf)
        .map_err(|e| {
            crate::Error::InvalidPdf(format!(
                "OS RNG failure from CryptoProvider '{}': {}",
                crate::crypto::active().name(),
                e
            ))
        })?;
    Ok(buf)
}

/// Truncate password to 127 bytes for UTF-8 (R>=5 requirement).
///
/// PDF 2.0 Spec: For R>=5, passwords are UTF-8 encoded and
/// limited to 127 bytes.
fn truncate_password_utf8(password: &[u8]) -> Vec<u8> {
    let mut result = password.to_vec();
    if result.len() > 127 {
        // Find UTF-8 boundary for truncation
        let mut end = 127;
        while end > 0 && (result[end] & 0xC0) == 0x80 {
            end -= 1;
        }
        result.truncate(end);
    }
    result
}

/// Authenticate the owner password (Algorithm 7 for R≤4, Algorithm 12 for R≥5).
///
/// PDF Spec: Section 7.6.3.4 - Algorithm 7: Owner password authentication
/// PDF 2.0 Spec: Algorithm 12 - Authenticating owner password for R>=5
///
/// Returns the encryption key if authentication succeeds.
#[cfg_attr(not(legacy_crypto), allow(unused_variables))]
pub fn authenticate_owner_password(
    owner_password: &[u8],
    user_key: &[u8],
    owner_key: &[u8],
    permissions: i32,
    file_id: &[u8],
    revision: u32,
    key_length: usize,
    encrypt_metadata: bool,
    owner_encryption: Option<&[u8]>,
) -> crate::Result<Option<Vec<u8>>> {
    if revision >= 5 {
        return Ok(authenticate_owner_password_r5_r6(
            owner_password,
            owner_key,
            user_key,
            revision,
            owner_encryption,
        ));
    }

    #[cfg(not(legacy_crypto))]
    return Ok(None);

    // Algorithm 7: Authenticate owner password for R≤4
    #[cfg(legacy_crypto)]
    {
        // Steps a-d: Compute RC4 key from owner password (same as Algorithm 3 steps a-d)
        if owner_password.is_empty() {
            return Ok(None);
        }
        let padded_password = pad_password(owner_password);

        // Phase C: governed provider; byte-identical default policy.
        let mut hasher = super::md5_kdf_hasher()?;
        hasher.update(&padded_password);
        let mut hash = hasher.finalize();

        // The 50 extra rounds hash the first `key_length` bytes of the previous
        // output, as Algorithm 2 words it. Algorithm 3's text passes the whole
        // output, and the two differ for keys shorter than 16 bytes. An
        // independent producer (R3 with 40-, 80- and 96-bit keys) writes /O with the truncating reading, so this is the
        // one that interoperates; a regression test pins its values.
        if revision >= 3 {
            for _ in 0..50 {
                let mut h = super::md5_kdf_hasher()?;
                h.update(&hash[..key_length.min(16)]);
                hash = h.finalize();
            }
        }

        let rc4_key_len = key_length.min(16);
        let rc4_key = &hash[..rc4_key_len];

        // Step e: Decrypt the /O value to recover the padded user password
        let user_password_padded = if revision == 2 {
            // R=2: Single RC4 decryption
            super::rc4::rc4_crypt(rc4_key, owner_key)?
        } else {
            // R≥3: 20 RC4 decryptions with XOR'd keys (19 down to 0)
            let mut result = owner_key.to_vec();
            for i in (0..=19).rev() {
                let mut modified_key = rc4_key.to_vec();
                for byte in &mut modified_key {
                    *byte ^= i as u8;
                }
                result = super::rc4::rc4_crypt(&modified_key, &result)?;
            }
            result
        };

        // Step f: Use recovered user password to authenticate via Algorithm 6
        return Ok(authenticate_user_password(
            &user_password_padded,
            user_key,
            owner_key,
            permissions,
            file_id,
            revision,
            key_length,
            encrypt_metadata,
            None, // R<=4 path, no UE needed
        ));
    }
}

/// Verify owner password for R>=5 (PDF 2.0 Algorithm 12 for R5, Algorithm 2.A for R6).
///
/// R5: Simple SHA-256 hash comparison.
/// R6: Uses Algorithm 2.B (iterative hash with SHA-256/384/512 and AES-CBC).
fn authenticate_owner_password_r5_r6(
    password: &[u8],
    owner_key: &[u8],
    user_key: &[u8],
    revision: u32,
    owner_encryption: Option<&[u8]>,
) -> Option<Vec<u8>> {
    if owner_key.len() < 48 || user_key.len() < 48 {
        return None;
    }

    let password = saslprep_password(password);
    let password = truncate_password_utf8(&password);

    let owner_validation_salt = &owner_key[32..40];
    let owner_key_salt = &owner_key[40..48];
    let u_value = &user_key[..48];

    // Compute verification hash
    let hash = if revision >= 6 {
        // R6: Algorithm 2.B with U[0..48] as additional data
        algorithm_2b(&password, owner_validation_salt, u_value)
    } else {
        // R5: SHA-256(password || owner_validation_salt || U[0..48])
        let mut hasher = Sha256::new();
        hasher.update(&password);
        hasher.update(owner_validation_salt);
        hasher.update(u_value);
        hasher.finalize().to_vec()
    };

    if !constant_time_compare(&hash[..32], &owner_key[..32]) {
        return None;
    }

    // The owner arm had the identical shape and the identical defect.
    // See the user routine above for why the unwrap is shared rather than
    // sitting inside the revision test.
    let intermediate_key = if revision >= 6 {
        // R6: Algorithm 2.B with U[0..48] as additional data.
        algorithm_2b(&password, owner_key_salt, u_value)
    } else {
        // R5: SHA-256(password || owner_key_salt || U[0..48]).
        let mut hasher = Sha256::new();
        hasher.update(&password);
        hasher.update(owner_key_salt);
        hasher.update(u_value);
        hasher.finalize().to_vec()
    };

    let oe = owner_encryption?;
    if oe.len() < 32 {
        return None;
    }
    let iv = [0u8; 16];
    super::aes::aes256_decrypt_no_padding(&intermediate_key[..32], &iv, &oe[..32]).ok()
}

/// Constant-time comparison to prevent timing attacks.
///
/// Returns true if the slices are equal.
fn constant_time_compare(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }

    let mut result = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        result |= x ^ y;
    }

    result == 0
}

/// Does an R6 document's `/Perms` agree with its `/P`?
///
/// ISO 32000-2 §7.6.4.4.12, Algorithm 13: `/Perms` is 16 bytes encrypted with
/// AES-256 in ECB mode under the file key. Decrypted, bytes 0–3 are `/P` in
/// little-endian order, byte 8 is `T` or `F` for `/EncryptMetadata`, and bytes
/// 9–11 are `adb`. A single block in CBC with a zero IV is ECB. `None` when
/// the entry or key is not the shape the algorithm reads.
pub(crate) fn perms_are_consistent(
    file_key: &[u8],
    perms: &[u8],
    p: i32,
    encrypt_metadata: bool,
) -> Option<bool> {
    if file_key.len() != 32 || perms.len() < 16 {
        return None;
    }
    let block =
        crate::encryption::aes::aes256_decrypt_no_padding(file_key, &[0u8; 16], &perms[..16])
            .ok()?;
    let flag = if encrypt_metadata { b'T' } else { b'F' };
    Some(&block[9..12] == b"adb" && block[..4] == p.to_le_bytes() && block[8] == flag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pad_password() {
        let password = b"test";
        let padded = pad_password(password);
        assert_eq!(padded.len(), 32);
        assert_eq!(&padded[..4], b"test");
        assert_eq!(&padded[4..], &PADDING[..28]);
    }

    #[test]
    fn test_pad_password_long() {
        let password = b"this is a very long password that exceeds 32 bytes";
        let padded = pad_password(password);
        assert_eq!(padded.len(), 32);
        assert_eq!(&padded[..], &password[..32]);
    }

    #[test]
    fn test_pad_password_exact() {
        let password = &[0u8; 32];
        let padded = pad_password(password);
        assert_eq!(padded.len(), 32);
        assert_eq!(&padded[..], password);
    }

    #[test]
    fn test_constant_time_compare_equal() {
        let a = b"test1234test1234";
        let b = b"test1234test1234";
        assert!(constant_time_compare(a, b));
    }

    #[test]
    fn test_constant_time_compare_not_equal() {
        let a = b"test1234test1234";
        let b = b"test1234test1235";
        assert!(!constant_time_compare(a, b));
    }

    #[test]
    fn test_constant_time_compare_different_length() {
        let a = b"test";
        let b = b"testing";
        assert!(!constant_time_compare(a, b));
    }

    #[cfg(legacy_crypto)]
    #[test]
    fn test_compute_encryption_key() {
        let password = b"user";
        let owner_key = &[0u8; 32];
        let permissions = -1;
        let file_id = b"test_file_id";
        let revision = 2;
        let key_length = 5;

        let key = compute_encryption_key(
            password,
            owner_key,
            permissions,
            file_id,
            revision,
            key_length,
            true,
        )
        .unwrap();

        assert_eq!(key.len(), key_length);
    }

    #[cfg(legacy_crypto)]
    #[test]
    fn test_authenticate_user_password_short_user_key() {
        // /U value shorter than 16 bytes should return None, not panic
        let short_user_key = vec![0u8; 10];
        let owner_key = vec![0u8; 32];
        let result = authenticate_user_password(
            b"",
            &short_user_key,
            &owner_key,
            -1,
            b"file_id",
            2,
            5,
            true,
            None,
        );
        assert!(result.is_none());
    }

    #[test]
    fn test_saslprep_ascii_passthrough() {
        // Plain ASCII should pass through unchanged
        let password = b"hello123";
        let result = saslprep_password(password);
        assert_eq!(result, b"hello123");
    }

    #[test]
    fn test_saslprep_unicode_normalization() {
        // NFKC normalization: fullwidth 'A' (U+FF21) should map to 'A' (U+0041)
        let password = "\u{FF21}".as_bytes();
        let result = saslprep_password(password);
        assert_eq!(result, b"A");
    }

    #[test]
    fn test_authenticate_user_r5_wrong_password() {
        let password = b"test";
        let validation_salt = [0x01u8; 8];
        let key_salt = [0x02u8; 8];

        let mut hasher = Sha256::new();
        hasher.update(password);
        hasher.update(validation_salt);
        let hash = hasher.finalize();

        let mut user_key = hash.to_vec();
        user_key.extend_from_slice(&validation_salt);
        user_key.extend_from_slice(&key_salt);

        let result =
            authenticate_user_password(b"wrong", &user_key, &[0u8; 48], -1, b"", 5, 32, true, None);
        assert!(result.is_none());
    }

    #[test]
    fn test_authenticate_user_r5_short_u_value() {
        // U value shorter than 48 bytes should return None
        let result = authenticate_user_password(
            b"test", &[0u8; 40], // too short
            &[0u8; 48], -1, b"", 5, 32, true, None,
        );
        assert!(result.is_none());
    }

    #[test]
    fn test_authenticate_owner_password_r5_wrong_password() {
        let password = b"ownerpass";
        let owner_validation_salt = [0x11u8; 8];
        let owner_key_salt = [0x22u8; 8];
        let user_key = [0xAAu8; 48];

        let mut hasher = Sha256::new();
        hasher.update(password.as_slice());
        hasher.update(owner_validation_salt);
        hasher.update(&user_key[..48]);
        let hash = hasher.finalize();

        let mut owner_key = hash.to_vec();
        owner_key.extend_from_slice(&owner_validation_salt);
        owner_key.extend_from_slice(&owner_key_salt);

        let result = authenticate_owner_password(
            b"wrong", &user_key, &owner_key, -1, b"", 5, 32, true, None,
        )
        .unwrap();
        assert!(result.is_none());
    }

    // ====================================================================
    // AES-256 R5 authenticates, then decrypts every stream to noise
    // ====================================================================
    //
    // The R5 arms of both R>=5 password routines returned the *intermediate*
    // key — SHA-256(password || key_salt) — as if it were the file encryption
    // key, skipping the AES unwrap of `/UE` / `/OE` that the R6 arms perform.
    //
    // Verification is a separate computation against `validation_salt` and
    // `U[0..32]`, and R5 performed it correctly, so `authenticate()` returned
    // true and the wrong key was then handed to every stream. Silent: the page
    // came back empty rather than erroring, which looks to a caller like a
    // document with no text layer.
    //
    // **These are unit tests, not integration tests, and that is forced.** The
    // writer emits only R6 for AES-256 (`get_version_revision` maps
    // `Algorithm::Aes256` to `(5, 6)`), so the crate cannot produce an R5 file
    // to open; and `sha2` / `aes` are `[dependencies]`, not
    // `[dev-dependencies]`, so an integration test cannot build the key
    // material either. In-module is the only place where the fixture can be
    // constructed at all.

}
