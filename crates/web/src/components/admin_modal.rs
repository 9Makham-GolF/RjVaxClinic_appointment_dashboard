use crate::storage::{
    load_rate_limiter, now_unix_secs, save_rate_limiter, set_admin_unlocked,
};
use crate::webauthn::{authenticate_admin_passkey, is_webauthn_supported};
use leptos::*;
use rjvax_core::{verify_password, verify_totp_with_step, ClinicState};

#[component]
pub fn AdminModal(
    open: ReadSignal<bool>,
    set_open: WriteSignal<bool>,
    state: ReadSignal<ClinicState>,
    set_is_admin: WriteSignal<bool>,
    on_toast: Callback<String>,
) -> impl IntoView {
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

        let allowed_ids: Vec<String> = state
            .get()
            .admin_auth
            .passkeys
            .iter()
            .map(|p| p.id.clone())
            .collect();
        if allowed_ids.is_empty() {
            set_error_msg.set(Some("ยังไม่ได้ลงทะเบียน Passkey / Biometrics ในระบบ".to_string()));
            return;
        }

        set_error_msg.set(None);
        set_passkey_busy.set(true);

        spawn_local(async move {
            match authenticate_admin_passkey(&allowed_ids).await {
                Ok(_) => {
                    let mut lim = load_rate_limiter();
                    lim.reset_failures();
                    save_rate_limiter(&lim);
                    set_admin_unlocked(true);
                    set_is_admin.set(true);
                    set_password.set(String::new());
                    set_totp_code.set(String::new());
                    set_error_msg.set(None);
                    set_open.set(false);
                    on_toast.call("ยืนยันตัวตนด้วย Passkey / Biometrics สำเร็จ (ล็อกอัตโนมัติใน 15 นาที)".to_string());
                }
                Err(msg) => {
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
            set_admin_unlocked(true);
            set_is_admin.set(true);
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
    };

    view! {
        {move || open.get().then(|| {
            let st = state.get();
            let need_totp = st.admin_auth.totp_enabled;
            let has_passkeys = !st.admin_auth.passkeys.is_empty() && is_webauthn_supported();
            view! {
                <div class="modal-backdrop" on:click=move |_| set_open.set(false)>
                    <div class="modal-card" on:click=move |ev| ev.stop_propagation()>
                        <h2 style="margin: 0 0 6px; font-size: 19px;">"เข้าสู่ระบบผู้ดูแล (Admin)"</h2>
                        <p class="muted" style="margin: 0 0 14px;">
                            "สำหรับจัดการวันหยุดราชการ วันเปิดเฉพาะกิจ และการตั้งค่าคลินิกเท่านั้น"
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
                                    "🔐 เข้าสู่ระบบด้วย Passkey / สแกนนิ้ว / ใบหน้า"
                                }}
                            </button>
                            <div class="auth-divider"><span>"หรือเข้าสู่ระบบด้วยรหัสผ่าน"</span></div>
                        })}

                        <form on:submit=submit>
                            <div class="field" style="margin-bottom: 12px;">
                                <label>"รหัสผ่านผู้ดูแลระบบ (admin)"</label>
                                <input
                                    type="password"
                                    autocomplete="current-password"
                                    placeholder="กรอกรหัสผ่าน"
                                    prop:value=password
                                    on:input=move |ev| set_password.set(event_target_value(&ev))
                                />
                            </div>

                            {need_totp.then(|| view! {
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
                                <button type="submit" class="btn btn-primary">"ปลดล็อกสิทธิ์"</button>
                            </div>
                        </form>
                    </div>
                </div>
            }
        })}
    }
}
