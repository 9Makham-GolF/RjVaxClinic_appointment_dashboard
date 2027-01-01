use rjvax_core::{ClinicState, RateLimiter};
use web_sys::window;

const STATE_KEY: &str = "rjvax_clinic_state_v33";
const RATE_LIMIT_KEY: &str = "rjvax_rate_limit_v33";
const ADMIN_EXPIRY_KEY: &str = "rjvax_admin_expiry_v33";
const GH_TOKEN_KEY: &str = "rjvax_gh_pat_device";
const LEGACY_GH_TOKEN_KEY: &str = "rjvax_gh_pat_session";
const ADMIN_SESSION_TTL_SECS: u64 = 15 * 60;

fn local_storage() -> Option<web_sys::Storage> {
    window()?.local_storage().ok()?
}

fn session_storage() -> Option<web_sys::Storage> {
    window()?.session_storage().ok()?
}

pub fn now_unix_secs() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

pub fn load_state() -> ClinicState {
    if let Some(ls) = local_storage() {
        if let Ok(Some(raw)) = ls.get_item(STATE_KEY) {
            if let Ok(st) = ClinicState::from_json(&raw) {
                return st;
            }
        }
    }
    ClinicState::default()
}

pub fn save_state(state: &ClinicState) {
    if let (Some(ls), Ok(raw)) = (local_storage(), state.to_json_pretty()) {
        let _ = ls.set_item(STATE_KEY, &raw);
    }
}

pub fn load_rate_limiter() -> RateLimiter {
    if let Some(ls) = local_storage() {
        if let Ok(Some(raw)) = ls.get_item(RATE_LIMIT_KEY) {
            if let Ok(rl) = serde_json::from_str::<RateLimiter>(&raw) {
                return rl;
            }
        }
    }
    RateLimiter::default()
}

pub fn save_rate_limiter(rl: &RateLimiter) {
    if let (Some(ls), Ok(raw)) = (local_storage(), serde_json::to_string(rl)) {
        let _ = ls.set_item(RATE_LIMIT_KEY, &raw);
    }
}

pub fn is_admin_unlocked() -> bool {
    let now = now_unix_secs();
    if let Some(ss) = session_storage() {
        if let Ok(Some(exp_str)) = ss.get_item(ADMIN_EXPIRY_KEY) {
            if let Ok(exp) = exp_str.parse::<u64>() {
                if now < exp {
                    return true;
                }
            }
        }
        let _ = ss.remove_item(ADMIN_EXPIRY_KEY);
    }
    false
}

pub fn set_admin_unlocked(unlocked: bool) {
    if let Some(ss) = session_storage() {
        if unlocked {
            let exp = now_unix_secs().saturating_add(ADMIN_SESSION_TTL_SECS);
            let _ = ss.set_item(ADMIN_EXPIRY_KEY, &exp.to_string());
        } else {
            // Only lock Admin session; keep the device's saved GitHub PAT intact
            let _ = ss.remove_item(ADMIN_EXPIRY_KEY);
        }
    }
}

pub fn touch_admin_session() {
    if is_admin_unlocked() {
        set_admin_unlocked(true);
    }
}

/// Loads saved GitHub Fine-Grained PAT from localStorage (persists across logout & app restarts).
pub fn load_gh_token() -> String {
    if let Some(ls) = local_storage() {
        if let Ok(Some(tok)) = ls.get_item(GH_TOKEN_KEY) {
            if !tok.trim().is_empty() {
                return tok;
            }
        }
    }
    // Migrate legacy sessionStorage token if present
    if let Some(ss) = session_storage() {
        if let Ok(Some(tok)) = ss.get_item(LEGACY_GH_TOKEN_KEY) {
            if !tok.trim().is_empty() {
                save_gh_token(&tok);
                let _ = ss.remove_item(LEGACY_GH_TOKEN_KEY);
                return tok;
            }
        }
    }
    String::new()
}

pub fn save_gh_token(token: &str) {
    if let Some(ls) = local_storage() {
        if token.trim().is_empty() {
            let _ = ls.remove_item(GH_TOKEN_KEY);
        } else {
            let _ = ls.set_item(GH_TOKEN_KEY, token.trim());
        }
    }
}

pub fn clear_gh_token() {
    if let Some(ls) = local_storage() {
        let _ = ls.remove_item(GH_TOKEN_KEY);
    }
    if let Some(ss) = session_storage() {
        let _ = ss.remove_item(LEGACY_GH_TOKEN_KEY);
    }
}

pub fn copy_text(text: &str) {
    if let Some(win) = window() {
        let nav = win.navigator();
        let cb = nav.clipboard();
        let _ = cb.write_text(text);
    }
}

pub fn trigger_print() {
    if let Some(win) = window() {
        let _ = win.print();
    }
}
