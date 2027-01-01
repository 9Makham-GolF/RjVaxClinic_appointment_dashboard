use crate::components::password_input::PasswordInput;
use crate::storage::{
    load_rate_limiter, now_unix_secs, save_rate_limiter, save_state, set_auth_session, AuthSession,
};
use crate::sync::auto_sync_if_configured;
use crate::webauthn::{authenticate_admin_passkey, is_webauthn_supported, AllowedPasskey};
use leptos::*;
use rjvax_core::{verify_password, verify_totp_with_step, ClinicState};

fn now_iso_bkk() -> String {
    let d = js_sys::Date::new_0();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+07:00",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes(),
        d.get_seconds()
    )
}

#[component]
pub fn AdminModal(
    open: ReadSignal<bool>,
    set_open: WriteSignal<bool>,
    state: ReadSignal<ClinicState>,
    set_state: WriteSignal<ClinicState>,
    set_auth_session_sig: WriteSignal<AuthSession>,
    on_toast: Callback<String>,
) -> impl IntoView {
    let (username, set_username) = create_signal("admin".to_string());
    let (password, set_password) = create_signal(String::new());
    let (totp_code, set_totp_code) = create_signal(String::new());
    let (error_msg, set_error_msg) = create_signal(Option::<String>::None);
    let (passkey_busy, set_passkey_busy) = create_signal(false);

    let login_with_passkey = move |_| {
        let now_secs = now_unix_secs();
        let limiter = load_rate_limiter();
        if let Some(wait) = limiter.is_locked(now_secs) {
            set_error_msg.set(Some(format!(
                "พยายามเข้าสู่ระบบผิดเกินกำหนด กรุณารอ {} วินาที",
                wait
            )));
            return;
        }

        let st_snap = state.get();
        let mut allowed_creds: Vec<AllowedPasskey> = st_snap
            .admin_auth
            .passkeys
            .iter()
            .filter(|p| p.enabled)
            .map(|p| AllowedPasskey {
                id: p.id.clone(),
                public_key_spki: p.public_key_spki.clone(),
                alg: p.alg,
            })
            .collect();
        for a in st_snap.admin_auth.assistants.iter().filter(|a| a.enabled) {
            for p in a.passkeys.iter().filter(|p| p.enabled) {
                allowed_creds.push(AllowedPasskey {
                    id: p.id.clone(),
                    public_key_spki: p.public_key_spki.clone(),
                    alg: p.alg,
                });
            }
        }
        if allowed_creds.is_empty() {
            set_error_msg.set(Some(
                "ไม่มีอุปกรณ์ที่เปิดใช้งาน Passkey / Biometrics ในระบบ (หรือถูกระงับสิทธิ์อยู่)".to_string(),
            ));
            return;
        }

        set_error_msg.set(None);
        set_passkey_busy.set(true);

        spawn_local(async move {
            match authenticate_admin_passkey(&allowed_creds).await {
                Ok(matched_id) => {
                    let cur = state.get();
                    let is_admin_pk = cur
                        .admin_auth
                        .passkeys
                        .iter()
                        .any(|p| p.id == matched_id && p.enabled);

                    if is_admin_pk {
                        let mut lim = load_rate_limiter();
                        lim.reset_failures();
                        save_rate_limiter(&lim);

                        let mut synced_state = None;
                        set_state.update(|st| {
                            st.record_passkey_login(&matched_id, now_iso_bkk());
                            save_state(st);
                            synced_state = Some(st.clone());
                        });
                        if let Some(st) = synced_state {
                            auto_sync_if_configured(st, on_toast);
                        }

                        set_auth_session(&AuthSession::Admin);
                        set_auth_session_sig.set(AuthSession::Admin);
                        set_password.set(String::new());
                        set_totp_code.set(String::new());
                        set_error_msg.set(None);
                        set_open.set(false);
                        on_toast.call("ยืนยันตัวตนผู้ดูแลระบบด้วย Biometrics สำเร็จ (ล็อกอัตโนมัติใน 15 นาที)".to_string());
                    } else if let Some((asst_u, asst_name)) = cur
                        .admin_auth
                        .assistants
                        .iter()
                        .find(|a| a.enabled && a.passkeys.iter().any(|p| p.id == matched_id && p.enabled))
                        .map(|a| (a.username.clone(), a.display_name.clone()))
                    {
                        let mut lim = load_rate_limiter();
                        lim.reset_failures();
                        save_rate_limiter(&lim);

                        let mut synced_state = None;
                        set_state.update(|st| {
                            st.record_assistant_passkey_login(&asst_u, &matched_id, now_iso_bkk());
                            save_state(st);
                            synced_state = Some(st.clone());
                        });
                        if let Some(st) = synced_state {
                            auto_sync_if_configured(st, on_toast);
                        }

                        let sess = AuthSession::Assistant {
                            username: asst_u,
                            display_name: asst_name.clone(),
                        };
                        set_auth_session(&sess);
                        set_auth_session_sig.set(sess);
                        set_password.set(String::new());
                        set_totp_code.set(String::new());
                        set_error_msg.set(None);
                        set_open.set(false);
                        on_toast.call(format!(
                            "เข้าสู่ระบบผู้ช่วย ({asst_name}) ด้วย Biometrics สำเร็จ"
                        ));
                    } else {
                        set_error_msg.set(Some(
                            "อุปกรณ์หรือบัญชีนี้ถูกระงับสิทธิ์อยู่ ไม่สามารถเข้าสู่ระบบได้".to_string(),
                        ));
                    }
                }
                Err(msg) => {
                    let mut lim = load_rate_limiter();
                    lim.record_failure(now_unix_secs());
                    save_rate_limiter(&lim);
                    set_error_msg.set(Some(msg));
                }
            }
            set_passkey_busy.set(false);
        });
    };

    let submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let now_secs = now_unix_secs();
        let mut limiter = load_rate_limiter();

        if let Some(wait) = limiter.is_locked(now_secs) {
            set_error_msg.set(Some(format!(
                "พยายามเข้าสู่ระบบผิดเกินกำหนด กรุณารอ {} วินาที",
                wait
            )));
            return;
        }

        let st = state.get();
        let input_user = username.get().trim().to_lowercase();
        let is_main_admin = input_user.is_empty() || input_user == st.admin_auth.username.to_lowercase();

        if is_main_admin {
            let pw_ok = verify_password(
                &password.get(),
                &st.admin_auth.username,
                &st.admin_auth.password_hash,
            );

            let totp_step = if st.admin_auth.totp_enabled {
                verify_totp_with_step(
                    &st.admin_auth.totp_secret_base32,
                    &totp_code.get(),
                    now_secs,
                    limiter.last_used_totp_step,
                )
            } else {
                Some(limiter.last_used_totp_step)
            };

            if pw_ok && totp_step.is_some() {
                limiter.reset_failures();
                if let Some(step) = totp_step {
                    limiter.last_used_totp_step = step;
                }
                save_rate_limiter(&limiter);

                let used_2fa = st.admin_auth.totp_enabled;
                let mut synced_state = None;
                set_state.update(|s| {
                    s.push_log(
                        now_iso_bkk(),
                        "admin",
                        "LOGIN_PASSWORD",
                        if used_2fa {
                            "เข้าสู่ระบบ Admin ด้วยรหัสผ่าน + 2FA".to_string()
                        } else {
                            "เข้าสู่ระบบ Admin ด้วยรหัสผ่าน".to_string()
                        },
                    );
                    save_state(s);
                    synced_state = Some(s.clone());
                });
                if let Some(s) = synced_state {
                    auto_sync_if_configured(s, on_toast);
                }

                set_auth_session(&AuthSession::Admin);
                set_auth_session_sig.set(AuthSession::Admin);
                set_password.set(String::new());
                set_totp_code.set(String::new());
                set_error_msg.set(None);
                set_open.set(false);
                on_toast.call("ปลดล็อกสิทธิ์ผู้ดูแลระบบแล้ว (ล็อกอัตโนมัติใน 15 นาที)".to_string());
            } else {
                limiter.record_failure(now_secs);
                save_rate_limiter(&limiter);
                set_error_msg.set(Some(if !pw_ok {
                    "รหัสผ่านผู้ดูแลระบบไม่ถูกต้อง".to_string()
                } else {
                    "รหัส 2FA (TOTP) 6 หลักไม่ถูกต้องหรือถูกใช้งานไปแล้ว".to_string()
                }));
            }
        } else {
            // Assistant Admin login flow
            let found = st
                .admin_auth
                .assistants
                .iter()
                .find(|a| a.username == input_user)
                .cloned();

            match found {
                None => {
                    limiter.record_failure(now_secs);
                    save_rate_limiter(&limiter);
                    set_error_msg.set(Some("ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง".to_string()));
                }
                Some(asst) if !asst.enabled => {
                    set_error_msg.set(Some("บัญชีผู้ช่วยผู้ดูแลระบบนี้ถูกระงับสิทธิ์อยู่".to_string()));
                }
                Some(asst) => {
                    let pw_ok = verify_password(&password.get(), &asst.username, &asst.password_hash);
                    if pw_ok {
                        limiter.reset_failures();
                        save_rate_limiter(&limiter);

                        let uname = asst.username.clone();
                        let dname = asst.display_name.clone();
                        let mut synced_state = None;
                        set_state.update(|s| {
                            s.record_assistant_login(&uname, now_iso_bkk());
                            save_state(s);
                            synced_state = Some(s.clone());
                        });
                        if let Some(s) = synced_state {
                            auto_sync_if_configured(s, on_toast);
                        }

                        let sess = AuthSession::Assistant {
                            username: uname,
                            display_name: dname.clone(),
                        };
                        set_auth_session(&sess);
                        set_auth_session_sig.set(sess);
                        set_password.set(String::new());
                        set_totp_code.set(String::new());
                        set_error_msg.set(None);
                        set_open.set(false);
                        on_toast.call(format!(
                            "เข้าสู่ระบบผู้ช่วยผู้ดูแลระบบ ({dname}) สำเร็จ - จัดการวันหยุดและวันเปิดเฉพาะกิจได้"
                        ));
                    } else {
                        limiter.record_failure(now_secs);
                        save_rate_limiter(&limiter);
                        set_error_msg.set(Some("ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง".to_string()));
                    }
                }
            }
        }
    };

    view! {
        {move || open.get().then(|| {
            let st = state.get();
            let is_main_admin_input = move || {
                let u = username.get().trim().to_lowercase();
                u.is_empty() || u == "admin"
            };
            let need_totp = st.admin_auth.totp_enabled;
            let has_any_pk = st.admin_auth.passkeys.iter().any(|p| p.enabled)
                || st.admin_auth.assistants.iter().any(|a| a.enabled && a.passkeys.iter().any(|p| p.enabled));
            let has_passkeys = has_any_pk && is_webauthn_supported();
            view! {
                <div class="modal-backdrop" on:click=move |_| set_open.set(false)>
                    <div class="modal-card" on:click=move |ev| ev.stop_propagation()>
                        <h2 style="margin: 0 0 6px; font-size: 19px;">"เข้าสู่ระบบผู้ดูแล / ผู้ช่วย"</h2>
                        <p class="muted" style="margin: 0 0 14px;">
                            "ผู้ดูแลระบบหลัก (admin) จัดการได้ทุกส่วน • ผู้ช่วยผู้ดูแลระบบช่วยเพิ่มหรือปรับวันหยุดและวันเปิดเฉพาะกิจได้"
                        </p>

                        {move || error_msg.get().map(|m| view! { <div class="alert-error">{m}</div> })}

                        {has_passkeys.then(|| view! {
                            <button
                                type="button"
                                class="btn btn-primary passkey-login-btn"
                                disabled=move || passkey_busy.get()
                                on:click=login_with_passkey
                            >
                                {move || if passkey_busy.get() {
                                    "กำลังรอยืนยันสแกนนิ้ว / ใบหน้า / Passkey..."
                                } else {
                                    "🔐 เข้าสู่ระบบ Admin ด้วย Passkey / สแกนนิ้ว / ใบหน้า"
                                }}
                            </button>
                            <div class="auth-divider"><span>"หรือเข้าสู่ระบบด้วยชื่อผู้ใช้และรหัสผ่าน"</span></div>
                        })}

                        <form on:submit=submit>
                            <div class="field" style="margin-bottom: 12px;">
                                <label>"ชื่อผู้ใช้ (admin หรือชื่อผู้ใช้ผู้ช่วย)"</label>
                                <input
                                    type="text"
                                    autocomplete="username"
                                    placeholder="admin"
                                    prop:value=username
                                    on:input=move |ev| set_username.set(event_target_value(&ev))
                                />
                            </div>

                            <div class="field" style="margin-bottom: 12px;">
                                <label>"รหัสผ่าน"</label>
                                <PasswordInput
                                    value=password
                                    on_input=Callback::new(move |v| set_password.set(v))
                                    placeholder="กรอกรหัสผ่าน"
                                    autocomplete="current-password"
                                />
                            </div>

                            {move || (need_totp && is_main_admin_input()).then(|| view! {
                                <div class="field" style="margin-bottom: 14px;">
                                    <label>"รหัส 2FA (Google / Microsoft Authenticator 6 หลัก)"</label>
                                    <input
                                        type="text"
                                        inputmode="numeric"
                                        autocomplete="one-time-code"
                                        maxlength="6"
                                        placeholder="000000"
                                        prop:value=totp_code
                                        on:input=move |ev| set_totp_code.set(event_target_value(&ev))
                                    />
                                </div>
                            })}

                            <div style="display: flex; gap: 8px; justify-content: flex-end; margin-top: 16px;">
                                <button type="button" class="btn" on:click=move |_| set_open.set(false)>"ยกเลิก"</button>
                                <button type="submit" class="btn btn-primary">"เข้าสู่ระบบ"</button>
                            </div>
                        </form>
                    </div>
                </div>
            }
        })}
    }
}
