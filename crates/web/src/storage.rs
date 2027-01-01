use rjvax_core::{ClinicState, RateLimiter};
use web_sys::window;

const STATE_KEY: &str = "rjvax_clinic_state_v31";
const RATE_LIMIT_KEY: &str = "rjvax_rate_limit_v31";
const ADMIN_EXPIRY_KEY: &str = "rjvax_admin_expiry_v31";
const GH_TOKEN_KEY: &str = "rjvax_gh_pat_session";
const ADMIN_SESSION_TTL_SECS: u64 = 15 * 60; // 15-minute auto-lock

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
            let _ = ss.remove_item(ADMIN_EXPIRY_KEY);
            let _ = ss.remove_item(GH_TOKEN_KEY);
        }
    }
}

pub fn touch_admin_session() {
    if is_admin_unlocked() {
        set_admin_unlocked(true);
    }
}

/// Store GitHub PAT in sessionStorage ONLY (cleared when browser tab closes)
pub fn load_gh_token() -> String {
    session_storage()
        .and_then(|ss| ss.get_item(GH_TOKEN_KEY).ok().flatten())
        .unwrap_or_default()
}

pub fn save_gh_token(token: &str) {
    if let Some(ss) = session_storage() {
        if token.trim().is_empty() {
            let _ = ss.remove_item(GH_TOKEN_KEY);
        } else {
            let _ = ss.set_item(GH_TOKEN_KEY, token.trim());
        }
    }
}

pub fn copy_text(text: &str) {
    if let Some(win) = window() {
        let nav = win.navigator();
        let cb = nav.clipboard();
        let _ = cb.write_text(text);
    }
}
