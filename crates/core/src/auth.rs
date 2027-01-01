use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};

type HmacSha1 = Hmac<Sha1>;

pub const PASSWORD_SALT: &str = "rjvax_clinic_sec_v2026";
const HASH_V2_PREFIX: &str = "v2$";
const HASH_V2_ROUNDS: u32 = 60_000;

/// Constant-time byte slice equality to prevent timing side-channel leaks.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// Legacy single-pass salted SHA-256 (retained solely for backward-compatible verification
/// of existing hashes stored in live `clinic_state.json`).
fn hash_password_v1(password: &str, username: &str) -> String {
    let mut hasher = Sha256::new();
    let payload = format!(
        "{}:{}:{}",
        password,
        PASSWORD_SALT,
        username.trim().to_lowercase()
    );
    hasher.update(payload.as_bytes());
    hex_encode(&hasher.finalize())
}

/// Hardened key-stretched salted SHA-256 (`v2$`, 60,000 rounds) for all new passwords
/// and password changes — pure Rust, zero external crypto dependencies.
pub fn hash_password(password: &str, username: &str) -> String {
    let normalized_user = username.trim().to_lowercase();
    let initial = format!("{}:{}:{}", password, PASSWORD_SALT, normalized_user);
    let mut digest = Sha256::digest(initial.as_bytes());
    let domain = normalized_user.as_bytes();
    for round in 1..HASH_V2_ROUNDS {
        let mut h = Sha256::new();
        h.update(digest);
        h.update(domain);
        h.update(round.to_be_bytes());
        digest = h.finalize();
    }
    format!("{}{}", HASH_V2_PREFIX, hex_encode(&digest))
}

/// Verifies either a hardened `v2$` hash or a legacy `v1` 64-hex hash in constant time.
pub fn verify_password(password: &str, username: &str, expected_hash: &str) -> bool {
    if password.len() > 128 {
        return false;
    }
    let computed = if expected_hash.starts_with(HASH_V2_PREFIX) {
        hash_password(password, username)
    } else {
        hash_password_v1(password, username)
    };
    constant_time_eq(computed.as_bytes(), expected_hash.as_bytes())
}

pub fn validate_password_strength(pw: &str) -> Result<(), &'static str> {
    if pw.len() < 10 {
        return Err("รหัสผ่านต้องมีอย่างน้อย 10 ตัวอักษร");
    }
    if pw.len() > 128 {
        return Err("รหัสผ่านต้องไม่เกิน 128 ตัวอักษร");
    }
    if !pw.chars().any(|c| c.is_ascii_uppercase()) {
        return Err("ต้องมีตัวพิมพ์ใหญ่อย่างน้อย 1 ตัว");
    }
    if !pw.chars().any(|c| c.is_ascii_lowercase()) {
        return Err("ต้องมีตัวพิมพ์เล็กอย่างน้อย 1 ตัว");
    }
    if !pw.chars().any(|c| c.is_ascii_digit()) {
        return Err("ต้องมีตัวเลขอย่างน้อย 1 ตัว");
    }
    Ok(())
}

pub fn generate_totp(secret_base32: &str, unix_secs: u64, step_offset: i64) -> Option<(String, u64)> {
    let clean: String = secret_base32
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '=')
        .collect::<String>()
        .to_uppercase();
    let key = BASE32_NOPAD.decode(clean.as_bytes()).ok()?;
    let counter = (unix_secs / 30) as i64 + step_offset;
    if counter < 0 {
        return None;
    }
    let step = counter as u64;
    let counter_bytes = step.to_be_bytes();

    let mut mac = HmacSha1::new_from_slice(&key).ok()?;
    mac.update(&counter_bytes);
    let result = mac.finalize().into_bytes();

    let offset = (result[19] & 0x0f) as usize;
    let bin_code = ((result[offset] as u32 & 0x7f) << 24)
        | ((result[offset + 1] as u32 & 0xff) << 16)
        | ((result[offset + 2] as u32 & 0xff) << 8)
        | (result[offset + 3] as u32 & 0xff);
    let otp = bin_code % 1_000_000;
    Some((format!("{:06}", otp), step))
}

pub fn verify_totp_with_step(
    secret_base32: &str,
    code: &str,
    unix_secs: u64,
    last_used_step: u64,
) -> Option<u64> {
    let trimmed = code.trim();
    if trimmed.len() != 6 || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    for offset in [-1i64, 0, 1] {
        if let Some((expected, step)) = generate_totp(secret_base32, unix_secs, offset) {
            if constant_time_eq(expected.as_bytes(), trimmed.as_bytes()) && step > last_used_step {
                return Some(step);
            }
        }
    }
    None
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RateLimiter {
    pub failed_attempts: u32,
    pub locked_until_secs: u64,
    #[serde(default)]
    pub last_used_totp_step: u64,
}

impl RateLimiter {
    pub fn is_locked(&self, now_secs: u64) -> Option<u64> {
        if now_secs < self.locked_until_secs {
            Some(self.locked_until_secs - now_secs)
        } else {
            None
        }
    }

    pub fn record_failure(&mut self, now_secs: u64) {
        self.failed_attempts = self.failed_attempts.saturating_add(1);
        let penalty = if self.failed_attempts >= 10 {
            900
        } else if self.failed_attempts >= 8 {
            120
        } else if self.failed_attempts >= 5 {
            30
        } else {
            0
        };
        if penalty > 0 {
            self.locked_until_secs = now_secs.saturating_add(penalty);
        }
    }

    pub fn reset_failures(&mut self) {
        self.failed_attempts = 0;
        self.locked_until_secs = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_verification_v2_and_legacy_v1() {
        let h_v2 = hash_password("Admin@RjVax2569", "admin");
        assert!(h_v2.starts_with(HASH_V2_PREFIX));
        assert!(verify_password("Admin@RjVax2569", "admin", &h_v2));
        assert!(!verify_password("wrong", "admin", &h_v2));

        // Legacy v1 hash compatibility
        let legacy_hash = "ab7ac7538d39134ea0e5ad4456fb1475223ce29d3968a1d876ca6f2a843b3dfc";
        assert!(verify_password("Admin@RjVax2569", "admin", legacy_hash));
        assert!(!verify_password("wrong", "admin", legacy_hash));

        assert!(validate_password_strength("Admin@RjVax2569").is_ok());
        assert!(validate_password_strength("short1A").is_err());
    }

    #[test]
    fn totp_replay_is_blocked() {
        let secret = "JBSWY3DPEHPK3PXP";
        let now = 1_700_000_000u64;
        let (code, step) = generate_totp(secret, now, 0).unwrap();
        assert_eq!(verify_totp_with_step(secret, &code, now, 0), Some(step));
        assert_eq!(verify_totp_with_step(secret, &code, now, step), None);
    }
}
