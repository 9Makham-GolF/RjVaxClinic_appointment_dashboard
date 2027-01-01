use crate::storage::{
    clear_gh_token, copy_text, load_gh_token, now_unix_secs, save_gh_token, save_state,
    touch_admin_session,
};
use crate::sync::{
    auto_sync_if_configured, push_state_to_github, DEFAULT_GH_OWNER, DEFAULT_GH_REPO,
};
use crate::webauthn::{
    build_totp_uri, generate_random_totp_secret, is_webauthn_supported, register_admin_passkey,
    render_qr_svg,
};
use leptos::*;
use rjvax_core::{
    hash_password, validate_password_strength, verify_totp_with_step, ClinicState,
};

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
pub fn SettingsView(
    state: ReadSignal<ClinicState>,
    set_state: WriteSignal<ClinicState>,
    is_admin: ReadSignal<bool>,
    on_toast: Callback<String>,
) -> impl IntoView {
    let (gh_token, set_gh_token) = create_signal(load_gh_token());
    let (syncing, set_syncing) = create_signal(false);
    let (new_pw, set_new_pw) = create_signal(String::new());

    // Passkey & Biometrics enrollment signals
    let (passkey_label, set_passkey_label) = create_signal(String::new());
    let (passkey_busy, set_passkey_busy) = create_signal(false);

    // 2FA TOTP Enrollment Wizard signals
    let (totp_setup_secret, set_totp_setup_secret) = create_signal(Option::<String>::None);
    let (totp_verify_code, set_totp_verify_code) = create_signal(String::new());

    let export_json = move |_| {
        if let Ok(raw) = state.get().to_json_pretty() {
            copy_text(&raw);
            on_toast.call("คัดลอกข้อมูลสำรอง clinic_state.json แล้ว".to_string());
        }
    };

    let push_github = move |_| {
        touch_admin_session();
        let token = gh_token.get();
        save_gh_token(&token);
        let st = state.get();
        set_syncing.set(true);
        spawn_local(async move {
            match push_state_to_github(&token, DEFAULT_GH_OWNER, DEFAULT_GH_REPO, &st).await {
                Ok(()) => on_toast.call("บันทึก Token และซิงค์ข้อมูลขึ้น GitHub สำเร็จแล้ว".to_string()),
                Err(e) => on_toast.call(e),
            }
            set_syncing.set(false);
        });
    };

    let clear_token = move |_| {
        touch_admin_session();
        clear_gh_token();
        set_gh_token.set(String::new());
        on_toast.call("ล้าง GitHub Token ออกจากเครื่องนี้แล้ว".to_string());
    };

    let change_password = move |_| {
        touch_admin_session();
        let pw = new_pw.get();
        if let Err(msg) = validate_password_strength(&pw) {
            on_toast.call(msg.to_string());
            return;
        }
        let mut synced_state = None;
        set_state.update(|st| {
            st.admin_auth.password_hash = hash_password(&pw, &st.admin_auth.username);
            st.updated_at = now_iso_bkk();
            save_state(st);
            synced_state = Some(st.clone());
        });
        set_new_pw.set(String::new());
        on_toast.call("เปลี่ยนรหัสผ่าน Admin แล้ว".to_string());
        if let Some(st) = synced_state {
            auto_sync_if_configured(st, on_toast);
        }
    };

    let register_passkey = move |_| {
        touch_admin_session();
        let st = state.get();
        let username = st.admin_auth.username.clone();
        let existing: Vec<String> = st.admin_auth.passkeys.iter().map(|p| p.id.clone()).collect();
        let label = {
            let raw = passkey_label.get();
            if raw.trim().is_empty() {
                "อุปกรณ์ Admin (Passkey / Biometrics)".to_string()
            } else {
                raw
            }
        };

        set_passkey_busy.set(true);
        spawn_local(async move {
            match register_admin_passkey(&username, &existing).await {
                Ok(cred_id) => {
                    let mut synced_state = None;
                    let mut err_opt = None;
                    set_state.update(|s| {
                        match s.add_passkey(cred_id, &label, now_iso_bkk()) {
                            Ok(()) => {
                                save_state(s);
                                synced_state = Some(s.clone());
                            }
                            Err(e) => err_opt = Some(e.to_string()),
                        }
                    });
                    if let Some(e) = err_opt {
                        on_toast.call(e);
                    } else {
                        set_passkey_label.set(String::new());
                        on_toast.call("ลงทะเบียน Passkey / Biometrics สำเร็จแล้ว".to_string());
                        if let Some(s) = synced_state {
                            auto_sync_if_configured(s, on_toast);
                        }
                    }
                }
                Err(msg) => on_toast.call(msg),
            }
            set_passkey_busy.set(false);
        });
    };

    let start_totp_setup = move |_| {
        touch_admin_session();
        let secret = generate_random_totp_secret();
        set_totp_setup_secret.set(Some(secret));
        set_totp_verify_code.set(String::new());
    };

    let confirm_totp_enable = move |_| {
        touch_admin_session();
        let Some(secret) = totp_setup_secret.get() else {
            return;
        };
        let code = totp_verify_code.get();
        let now_secs = now_unix_secs();
        if verify_totp_with_step(&secret, &code, now_secs, 0).is_none() {
            on_toast.call("รหัส 6 หลักไม่ถูกต้อง กรุณาลองใหม่อีกครั้ง".to_string());
            return;
        }
        let mut synced_state = None;
        set_state.update(|st| {
            st.admin_auth.totp_secret_base32 = secret.clone();
            st.admin_auth.totp_enabled = true;
            st.push_log(
                now_iso_bkk(),
                "admin",
                "ENABLE_2FA",
                "เปิดใช้งาน 2FA (Authenticator TOTP)".to_string(),
            );
            save_state(st);
            synced_state = Some(st.clone());
        });
        set_totp_setup_secret.set(None);
        set_totp_verify_code.set(String::new());
        on_toast.call("ยืนยันและเปิดใช้งาน 2FA สำเร็จแล้ว".to_string());
        if let Some(st) = synced_state {
            auto_sync_if_configured(st, on_toast);
        }
    };

    let disable_totp = move |_| {
        touch_admin_session();
        let mut synced_state = None;
        set_state.update(|st| {
            st.admin_auth.totp_enabled = false;
            st.push_log(
                now_iso_bkk(),
                "admin",
                "DISABLE_2FA",
                "ปิดใช้งาน 2FA (Authenticator TOTP)".to_string(),
            );
            save_state(st);
            synced_state = Some(st.clone());
        });
        set_totp_setup_secret.set(None);
        on_toast.call("ปิดใช้งาน 2FA แล้ว".to_string());
        if let Some(st) = synced_state {
            auto_sync_if_configured(st, on_toast);
        }
    };

    view! {
        <div class="card">
            <h2 class="card-title">"การตั้งค่าคลินิกและการสำรองข้อมูล"</h2>
            <div class="controls-row">
                <div class="field">
                    <label>"โหมดเกลี่ยวันนัดเริ่มต้น"</label>
                    <select
                        disabled=move || !is_admin.get()
                        prop:value=move || state.get().balance_mode
                        on:change=move |ev| {
                            touch_admin_session();
                            let val = event_target_value(&ev);
                            let mut synced_state = None;
                            set_state.update(|st| {
                                st.balance_mode = val;
                                st.updated_at = now_iso_bkk();
                                save_state(st);
                                synced_state = Some(st.clone());
                            });
                            on_toast.call("บันทึกโหมดเกลี่ยเริ่มต้นแล้ว".to_string());
                            if let Some(st) = synced_state {
                                auto_sync_if_configured(st, on_toast);
                            }
                        }
                    >
                        <option value="max_2">"เกลี่ยสมดุล (ไม่เกิน 2 วันซ้ำ)"</option>
                        <option value="max_1">"เข้มงวด (ไม่ซ้ำวันในสัปดาห์)"</option>
                        <option value="none">"ไม่เกลี่ย (เลื่อนเฉพาะวันหยุด)"</option>
                    </select>
                </div>
                <button class="btn" on:click=export_json>"คัดลอกไฟล์สำรอง (JSON Backup)"</button>
            </div>
            <p class="muted" style="margin-top: 10px; margin-bottom: 0;">
                "ระบบสำรองข้อมูลอัตโนมัติในโฟลเดอร์ backups/ บน GitHub ทุกสัปดาห์ และแยกไฟล์ข้อมูลคลินิกออกจากโค้ดโปรแกรม ทำให้การอัปเดตเวอร์ชันใหม่จะไม่ทับวันหยุด Passkey หรือ 2FA ที่ตั้งค่าไว้"
            </p>
            {move || (!is_admin.get()).then(|| view! {
                <p class="muted" style="margin-top: 8px; margin-bottom: 0;">
                    "ปลดล็อกสิทธิ์ผู้ดูแลระบบเพื่อเปลี่ยนค่าเริ่มต้น ลงทะเบียน Passkey / Biometrics ตั้งค่า 2FA หรือเปิด Auto-Sync"
                </p>
            })}
        </div>

        {move || is_admin.get().then(|| view! {
            // Passkey & Biometrics Management Card
            <div class="card">
                <div class="controls-row" style="align-items: center; margin-bottom: 6px;">
                    <h2 class="card-title" style="margin: 0;">"เข้าสู่ระบบด้วย Passkey & Biometrics"</h2>
                    <div class="spacer"></div>
                    {if is_webauthn_supported() {
                        view! { <span class="badge badge-ok">"รองรับ Face ID / Touch ID / Windows Hello / สแกนนิ้ว"</span> }.into_view()
                    } else {
                        view! { <span class="badge badge-shift">"เบราว์เซอร์นี้ยังไม่รองรับ WebAuthn"</span> }.into_view()
                    }}
                </div>
                <p class="muted" style="margin-top: 0;">
                    "ลงทะเบียนอุปกรณ์นี้เพื่อปลดล็อกสิทธิ์ Admin ด้วยการสแกนนิ้ว สแกนใบหน้า หรือ Passkey ได้ทันทีโดยไม่ต้องพิมพ์รหัสผ่าน"
                </p>

                <div class="controls-row" style="margin-bottom: 14px;">
                    <div class="field" style="flex: 1;">
                        <label>"ชื่ออุปกรณ์ (ไม่บังคับ)"</label>
                        <input
                            type="text"
                            maxlength="60"
                            placeholder="เช่น คอมพิวเตอร์เคาน์เตอร์คลินิก หรือ มือถือหัวหน้าคลินิก"
                            prop:value=passkey_label
                            on:input=move |ev| set_passkey_label.set(event_target_value(&ev))
                        />
                    </div>
                    <button
                        class="btn btn-primary"
                        disabled=move || passkey_busy.get() || !is_webauthn_supported()
                        on:click=register_passkey
                    >
                        {move || if passkey_busy.get() {
                            "กำลังรอการยืนยันจากอุปกรณ์..."
                        } else {
                            "+ ลงทะเบียน Passkey / สแกนนิ้ว / ใบหน้า"
                        }}
                    </button>
                </div>

                <div class="table-wrap">
                    <table>
                        <thead>
                            <tr>
                                <th>"ชื่ออุปกรณ์"</th>
                                <th>"วันที่ลงทะเบียน"</th>
                                <th style="text-align:right;">"จัดการ"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || {
                                let list = state.get().admin_auth.passkeys;
                                if list.is_empty() {
                                    view! {
                                        <tr>
                                            <td colspan="3" class="muted" style="text-align:center; padding: 12px;">
                                                "ยังไม่ได้ลงทะเบียน Passkey / Biometrics"
                                            </td>
                                        </tr>
                                    }.into_view()
                                } else {
                                    list.into_iter().map(|pk| {
                                        let pk_id = pk.id.clone();
                                        view! {
                                            <tr>
                                                <td class="date-main">{pk.label}</td>
                                                <td class="date-iso">{pk.created_at}</td>
                                                <td style="text-align:right;">
                                                    <button
                                                        class="btn btn-sm btn-danger"
                                                        on:click=move |_| {
                                                            touch_admin_session();
                                                            let mut synced_state = None;
                                                            set_state.update(|st| {
                                                                st.remove_passkey(&pk_id, now_iso_bkk());
                                                                save_state(st);
                                                                synced_state = Some(st.clone());
                                                            });
                                                            on_toast.call("ลบ Passkey ออกแล้ว".to_string());
                                                            if let Some(st) = synced_state {
                                                                auto_sync_if_configured(st, on_toast);
                                                            }
                                                        }
                                                    >"ลบ"</button>
                                                </td>
                                            </tr>
                                        }
                                    }).collect_view()
                                }
                            }}
                        </tbody>
                    </table>
                </div>
            </div>

            // 2FA (Google Authenticator / TOTP) + Password Card
            <div class="card">
                <div class="controls-row" style="align-items: center; margin-bottom: 10px;">
                    <h2 class="card-title" style="margin: 0;">"ยืนยันตัวตน 2 ชั้น (2FA Authenticator) & รหัสผ่าน"</h2>
                    <div class="spacer"></div>
                    {move || if state.get().admin_auth.totp_enabled {
                        view! { <span class="badge badge-ok">"2FA: เปิดใช้งานอยู่"</span> }.into_view()
                    } else {
                        view! { <span class="badge badge-shift">"2FA: ปิดอยู่"</span> }.into_view()
                    }}
                </div>

                <div class="controls-row" style="margin-bottom: 14px;">
                    {move || if state.get().admin_auth.totp_enabled {
                        view! {
                            <button class="btn btn-soft" on:click=start_totp_setup>"สร้าง QR Code 2FA ใหม่"</button>
                            <button class="btn btn-danger" on:click=disable_totp>"ปิดใช้งาน 2FA"</button>
                        }.into_view()
                    } else {
                        view! {
                            <button class="btn btn-primary" on:click=start_totp_setup>
                                "ตั้งค่าและเปิดใช้งาน 2FA (สแกน QR Code)"
                            </button>
                        }.into_view()
                    }}
                </div>

                {move || totp_setup_secret.get().map(|secret| {
                    let uri = build_totp_uri(&state.get().admin_auth.username, &secret);
                    let qr_svg = render_qr_svg(&uri).unwrap_or_default();
                    let secret_copy = secret.clone();
                    view! {
                        <div class="totp-setup-box">
                            <div class="totp-qr-col">
                                <div class="totp-qr-wrap" inner_html=qr_svg></div>
                                <span class="muted">"สแกนด้วย Google / Microsoft Authenticator"</span>
                            </div>
                            <div class="totp-info-col">
                                <div style="font-weight: 700; margin-bottom: 6px;">"ขั้นตอนเปิดใช้งาน 2FA (ปลอดภัยแบบออฟไลน์ 100%)"</div>
                                <p class="muted" style="margin: 0 0 8px;">
                                    "1. สแกน QR Code ด้านซ้าย หรือคัดลอกรหัสลับ (Setup Key) ไปวางในแอป Authenticator"
                                </p>
                                <div class="totp-secret-row">
                                    <code class="totp-secret-code">{secret.clone()}</code>
                                    <button
                                        class="btn btn-sm"
                                        on:click=move |_| {
                                            copy_text(&secret_copy);
                                            on_toast.call("คัดลอกรหัสลับ 2FA แล้ว".to_string());
                                        }
                                    >"คัดลอกรหัสลับ"</button>
                                </div>
                                <p class="muted" style="margin: 10px 0 6px;">
                                    "2. กรอกรหัส 6 หลักที่ขึ้นในแอปเพื่อยืนยันก่อนเปิดใช้งาน"
                                </p>
                                <div class="controls-row">
                                    <input
                                        type="text"
                                        inputmode="numeric"
                                        maxlength="6"
                                        placeholder="รหัส 6 หลัก เช่น 123456"
                                        style="width: 190px;"
                                        prop:value=totp_verify_code
                                        on:input=move |ev| set_totp_verify_code.set(event_target_value(&ev))
                                    />
                                    <button class="btn btn-primary" on:click=confirm_totp_enable>
                                        "ยืนยันและเปิดใช้งาน 2FA"
                                    </button>
                                    <button class="btn" on:click=move |_| set_totp_setup_secret.set(None)>
                                        "ยกเลิก"
                                    </button>
                                </div>
                            </div>
                        </div>
                    }
                })}

                <div class="controls-row" style="margin-top: 14px; padding-top: 14px; border-top: 1px solid var(--border);">
                    <div class="field" style="flex: 1;">
                        <label>"เปลี่ยนรหัสผ่าน Admin ใหม่ (≥10 ตัวอักษร, มีพิมพ์ใหญ่/เล็ก/ตัวเลข)"</label>
                        <input
                            type="password"
                            placeholder="กรอกรหัสผ่านใหม่"
                            prop:value=new_pw
                            on:input=move |ev| set_new_pw.set(event_target_value(&ev))
                        />
                    </div>
                    <button class="btn" on:click=change_password>"เปลี่ยนรหัสผ่าน"</button>
                </div>
            </div>

            // Auto-Sync Card
            <div class="card">
                <h2 class="card-title">"Auto-Sync ข้ามอุปกรณ์ทั้งหมดอัตโนมัติ (Admin)"</h2>
                <p class="muted" style="margin-top: 0;">
                    "ทุกอุปกรณ์ (คอมพิวเตอร์และมือถือ) จะดึงข้อมูลล่าสุดจาก GitHub อัตโนมัติทันทีที่เปิดแอปและทุก 60 วินาที เมื่อกรอก GitHub Fine-Grained PAT ด้านล่างครั้งเดียว ระบบจะจำไว้ในเครื่องนี้ (ไม่หายเมื่อออกจากระบบหรือปิดแอป) และซิงค์ทุกการแก้ไขวันหยุด Passkey หรือ 2FA ข้ามอุปกรณ์ให้อัตโนมัติ"
                </p>
                <div class="controls-row">
                    <div class="field" style="flex: 1;">
                        <label>"GitHub Fine-Grained Personal Access Token (จำไว้ในเครื่องนี้ • ป้องกันด้วยสิทธิ์ Admin)"</label>
                        <input
                            type="password"
                            placeholder="github_pat_..."
                            prop:value=gh_token
                            on:input=move |ev| {
                                let v = event_target_value(&ev);
                                set_gh_token.set(v.clone());
                                save_gh_token(&v);
                            }
                        />
                    </div>
                    <button
                        class="btn btn-primary"
                        disabled=move || syncing.get()
                        on:click=push_github
                    >
                        {move || if syncing.get() { "กำลังซิงค์..." } else { "เชื่อมต่อ & ซิงค์ทันที" }}
                    </button>
                    {move || (!gh_token.get().trim().is_empty()).then(|| view! {
                        <button class="btn btn-danger" on:click=clear_token>"ล้าง Token"</button>
                    })}
                </div>
            </div>

            // Audit Log Card
            <div class="card">
                <h2 class="card-title">"ประวัติการแก้ไขระบบ (Audit Log)"</h2>
                <div class="table-wrap">
                    <table>
                        <thead>
                            <tr>
                                <th>"เวลา"</th>
                                <th>"การกระทำ"</th>
                                <th>"รายละเอียด"</th>
                            </tr>
                        </thead>
                        <tbody>
                            <For
                                each=move || state.get().holiday_logs
                                key=|l| format!("{}-{}", l.timestamp, l.detail)
                                children=move |log| view! {
                                    <tr>
                                        <td class="date-iso">{log.timestamp}</td>
                                        <td><span class="badge badge-shift">{log.action}</span></td>
                                        <td>{log.detail}</td>
                                    </tr>
                                }
                            />
                        </tbody>
                    </table>
                </div>
            </div>
        })}
    }
}
