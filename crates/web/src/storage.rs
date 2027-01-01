use rjvax_core::{ClinicState, RateLimiter};
use web_sys::window;

const STATE_KEY: &str = "rjvax_clinic_state_v33";
const RATE_LIMIT_KEY: &str = "rjvax_rate_limit_v33";
const ADMIN_EXPIRY_KEY: &str = "rjvax_admin_expiry_v33";
const AUTH_ROLE_KEY: &str = "rjvax_auth_role_v42";
const AUTH_USER_KEY: &str = "rjvax_auth_user_v42";
const AUTH_NAME_KEY: &str = "rjvax_auth_name_v42";
const GH_TOKEN_KEY: &str = "rjvax_gh_pat_device";
const LEGACY_GH_TOKEN_KEY: &str = "rjvax_gh_pat_session";
const ADMIN_SESSION_TTL_SECS: u64 = 15 * 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthSession {
    None,
    Admin,
    Assistant {
        username: String,
        display_name: String,
    },
}

impl AuthSession {
    pub fn is_authenticated(&self) -> bool {
        !matches!(self, AuthSession::None)
    }

    pub fn is_admin(&self) -> bool {
        matches!(self, AuthSession::Admin)
    }

    pub fn can_edit_holidays(&self) -> bool {
        matches!(self, AuthSession::Admin | AuthSession::Assistant { .. })
    }

    pub fn actor_label(&self) -> String {
        match self {
            AuthSession::Admin => "admin".to_string(),
            AuthSession::Assistant {
                username,
                display_name,
            } => format!("ผู้ช่วย: {display_name} ({username})"),
            AuthSession::None => "guest".to_string(),
        }
    }
}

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

pub fn load_auth_session() -> AuthSession {
    let now = now_unix_secs();
    if let Some(ss) = session_storage() {
        if let Ok(Some(exp_str)) = ss.get_item(ADMIN_EXPIRY_KEY) {
            if let Ok(exp) = exp_str.parse::<u64>() {
                if now < exp {
                    let role = ss
                        .get_item(AUTH_ROLE_KEY)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| "admin".to_string());
                    if role == "assistant" {
                        let username = ss.get_item(AUTH_USER_KEY).ok().flatten().unwrap_or_default();
                        let display_name = ss
                            .get_item(AUTH_NAME_KEY)
                            .ok()
                            .flatten()
                            .unwrap_or_else(|| username.clone());
                        if !username.is_empty() {
                            return AuthSession::Assistant {
                                username,
                                display_name,
                            };
                        }
                    }
                    return AuthSession::Admin;
                }
            }
        }
        let _ = ss.remove_item(ADMIN_EXPIRY_KEY);
        let _ = ss.remove_item(AUTH_ROLE_KEY);
        let _ = ss.remove_item(AUTH_USER_KEY);
        let _ = ss.remove_item(AUTH_NAME_KEY);
    }
    AuthSession::None
}

pub fn set_auth_session(session: &AuthSession) {
    if let Some(ss) = session_storage() {
        match session {
            AuthSession::None => {
                let _ = ss.remove_item(ADMIN_EXPIRY_KEY);
                let _ = ss.remove_item(AUTH_ROLE_KEY);
                let _ = ss.remove_item(AUTH_USER_KEY);
                let _ = ss.remove_item(AUTH_NAME_KEY);
            }
            AuthSession::Admin => {
                let exp = now_unix_secs().saturating_add(ADMIN_SESSION_TTL_SECS);
                let _ = ss.set_item(ADMIN_EXPIRY_KEY, &exp.to_string());
                let _ = ss.set_item(AUTH_ROLE_KEY, "admin");
                let _ = ss.remove_item(AUTH_USER_KEY);
                let _ = ss.remove_item(AUTH_NAME_KEY);
            }
            AuthSession::Assistant {
                username,
                display_name,
            } => {
                let exp = now_unix_secs().saturating_add(ADMIN_SESSION_TTL_SECS);
                let _ = ss.set_item(ADMIN_EXPIRY_KEY, &exp.to_string());
                let _ = ss.set_item(AUTH_ROLE_KEY, "assistant");
                let _ = ss.set_item(AUTH_USER_KEY, username);
                let _ = ss.set_item(AUTH_NAME_KEY, display_name);
            }
        }
    }
}

pub fn touch_admin_session() {
    let cur = load_auth_session();
    if cur.is_authenticated() {
        set_auth_session(&cur);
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
