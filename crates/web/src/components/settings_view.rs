use crate::components::confirm_modal::ConfirmRequest;
use crate::storage::{
    clear_gh_token, copy_text, load_gh_token, now_unix_secs, save_gh_token, save_state,
    touch_admin_session,
};
use crate::sync::{
    auto_sync_if_configured, fetch_remote_state, push_state_to_github, DEFAULT_GH_OWNER,
    DEFAULT_GH_REPO,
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

fn is_holiday_log(action: &str) -> bool {
    action.contains("HOLIDAY") || action.contains("ADHOC")
}

fn is_login_log(action: &str) -> bool {
    action.starts_with("LOGIN_")
}

#[component]
pub fn SettingsView(
    state: ReadSignal<ClinicState>,
    set_state: WriteSignal<ClinicState>,
    is_admin: ReadSignal<bool>,
    ask_confirm: Callback<ConfirmRequest>,
    on_toast: Callback<String>,
) -> impl IntoView {
    let (gh_token, set_gh_token) = create_signal(load_gh_token());
    let (syncing, set_syncing) = create_signal(false);
    let (pulling, set_pulling) = create_signal(false);
    let (new_pw, set_new_pw) = create_signal(String::new());

    // Passkey & Biometrics enrollment signals
    let (passkey_label, set_passkey_label) = create_signal(String::new());
    let (passkey_busy, set_passkey_busy) = create_signal(false);

    // Assistant Admin enrollment signals
    let (asst_user, set_asst_user) = create_signal(String::new());
    let (asst_name, set_asst_name) = create_signal(String::new());
    let (asst_pw, set_asst_pw) = create_signal(String::new());

    // 2FA TOTP Enrollment Wizard signals
    let (totp_setup_secret, set_totp_setup_secret) = create_signal(Option::<String>::None);
    let (totp_verify_code, set_totp_verify_code) = create_signal(String::new());

    let export_json = move |_| {
        if let Ok(raw) = state.get().to_json_pretty() {
            copy_text(&raw);
            on_toast.call("คัดลอกข้อมูลสำรอง clinic_state.json แล้ว".to_string());
        }
    };

    let pull_from_github = move |_| {
        set_pulling.set(true);
        spawn_local(async move {
            match fetch_remote_state().await {
                Some(remote) => {
                    save_state(&remote);
                    set_state.set(remote);
                    on_toast.call("ดึงรายการอุปกรณ์และข้อมูลล่าสุดจาก GitHub แล้ว".to_string());
                }
                None => on_toast.call("ไม่สามารถดึงข้อมูลล่าสุดจาก GitHub ได้ในขณะนี้".to_string()),
            }
            set_pulling.set(false);
        });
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
        ask_confirm.call(ConfirmRequest {
            title: "ยืนยันการล้าง GitHub Token".to_string(),
            message: "ต้องการล้าง GitHub Fine-Grained PAT ออกจากเครื่องนี้หรือไม่? หลังล้างแล้วเครื่องนี้จะไม่สามารถซิงค์ข้อมูลขึ้น GitHub อัตโนมัติได้จนกว่าจะกรอกใหม่".to_string(),
            confirm_label: "ยืนยันล้าง Token".to_string(),
            is_danger: true,
            on_confirm: Callback::new(move |_| {
                touch_admin_session();
                clear_gh_token();
                set_gh_token.set(String::new());
                on_toast.call("ล้าง GitHub Token ออกจากเครื่องนี้แล้ว".to_string());
            }),
        });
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
            st.push_log(
                now_iso_bkk(),
                "admin",
                "CHANGE_PASSWORD",
                "เปลี่ยนรหัสผ่านผู้ดูแลระบบ (Admin)".to_string(),
            );
            save_state(st);
            synced_state = Some(st.clone());
        });
        set_new_pw.set(String::new());
        on_toast.call("เปลี่ยนรหัสผ่าน Admin แล้ว".to_string());
        if let Some(st) = synced_state {
            auto_sync_if_configured(st, on_toast);
        }
    };

    let add_assistant = move |_| {
        touch_admin_session();
        let u = asst_user.get();
        let n = asst_name.get();
        let pw = asst_pw.get();
        if let Err(msg) = validate_password_strength(&pw) {
            on_toast.call(msg.to_string());
            return;
        }
        let clean_u = u.trim().to_lowercase();
        let pw_hash = hash_password(&pw, &clean_u);
        let mut res = Ok(());
        let mut synced_state = None;
        set_state.update(|st| {
            res = st.add_assistant(&clean_u, &n, pw_hash.clone(), now_iso_bkk());
            if res.is_ok() {
                save_state(st);
                synced_state = Some(st.clone());
            }
        });
        match res {
            Ok(()) => {
                set_asst_user.set(String::new());
                set_asst_name.set(String::new());
                set_asst_pw.set(String::new());
                on_toast.call("เพิ่มผู้ช่วยผู้ดูแลระบบเรียบร้อยแล้ว".to_string());
                if let Some(st) = synced_state {
                    auto_sync_if_configured(st, on_toast);
                }
            }
            Err(e) => on_toast.call(e.to_string()),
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
                Ok(reg) => {
                    let mut synced_state = None;
                    let mut err_opt = None;
                    set_state.update(|s| {
                        match s.add_passkey_with_key(
                            reg.id,
                            &label,
                            reg.public_key_spki,
                            reg.alg,
                            &reg.device_info,
                            now_iso_bkk(),
                        ) {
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
                        on_toast.call("ลงทะเบียนอุปกรณ์และ Public Key สำเร็จแล้ว".to_string());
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
        ask_confirm.call(ConfirmRequest {
            title: "ยืนยันการปิดใช้งาน 2FA".to_string(),
            message: "ต้องการปิดการยืนยันตัวตน 2 ชั้น (Authenticator TOTP) หรือไม่? หลังปิดแล้วการเข้าสู่ระบบด้วยรหัสผ่านจะไม่ต้องกรอกรหัส 6 หลัก".to_string(),
            confirm_label: "ยืนยันปิด 2FA".to_string(),
            is_danger: true,
            on_confirm: Callback::new(move |_| {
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
            }),
        });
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
                <button class="btn btn-soft" disabled=move || pulling.get() on:click=pull_from_github>
                    {move || if pulling.get() { "กำลังดึงข้อมูล..." } else { "ดึงข้อมูลล่าสุดจาก GitHub" }}
                </button>
            </div>
            <p class="muted" style="margin-top: 10px; margin-bottom: 0;">
                "ระบบสำรองข้อมูลอัตโนมัติในโฟลเดอร์ backups/ บน GitHub ทุกสัปดาห์ และแยกไฟล์ข้อมูลคลินิกออกจากโค้ดโปรแกรม ทำให้การอัปเดตเวอร์ชันใหม่จะไม่ทับวันหยุด อุปกรณ์ Admin ผู้ช่วย หรือ 2FA ที่ตั้งค่าไว้"
            </p>
            {move || (!is_admin.get()).then(|| view! {
                <p class="muted" style="margin-top: 8px; margin-bottom: 0;">
                    "เฉพาะผู้ดูแลระบบหลัก (Admin) เท่านั้นที่สามารถจัดการอุปกรณ์ ผู้ช่วยผู้ดูแลระบบ ตั้งค่า 2FA หรือเปิด Auto-Sync ได้"
                </p>
            })}
        </div>

        {move || is_admin.get().then(|| view! {
            // Assistant Admins Management Card
            <div class="card">
                <div class="controls-row" style="align-items: center; margin-bottom: 6px;">
                    <div>
                        <h2 class="card-title" style="margin: 0 0 2px;">"จัดการผู้ช่วยผู้ดูแลระบบ (Assistant Admins)"</h2>
                        <div class="muted">"ผู้ช่วยสามารถเข้าสู่ระบบเพื่อเพิ่ม ระงับ หรือปรับวันหยุดและวันเปิดเฉพาะกิจได้เท่านั้น (ไม่สามารถแก้ไขตั้งค่าความปลอดภัย)"</div>
                    </div>
                </div>

                <div class="controls-row" style="margin: 12px 0 14px; padding: 12px; border-radius: 12px; background: var(--surface-subtle);">
                    <div class="field">
                        <label>"ชื่อผู้ใช้ (ภาษาอังกฤษ 3–32 ตัว)"</label>
                        <input
                            type="text"
                            maxlength="32"
                            placeholder="เช่น nurse01"
                            prop:value=asst_user
                            on:input=move |ev| set_asst_user.set(event_target_value(&ev))
                        />
                    </div>
                    <div class="field" style="flex: 1;">
                        <label>"ชื่อ-นามสกุลที่แสดง"</label>
                        <input
                            type="text"
                            maxlength="60"
                            placeholder="เช่น พว.สมศรี ใจดี"
                            prop:value=asst_name
                            on:input=move |ev| set_asst_name.set(event_target_value(&ev))
                        />
                    </div>
                    <div class="field" style="flex: 1;">
                        <label>"รหัสผ่าน (≥10 ตัว, พิมพ์ใหญ่/เล็ก/ตัวเลข)"</label>
                        <input
                            type="password"
                            placeholder="ตั้งรหัสผ่านให้ผู้ช่วย"
                            prop:value=asst_pw
                            on:input=move |ev| set_asst_pw.set(event_target_value(&ev))
                        />
                    </div>
                    <button class="btn btn-primary" on:click=add_assistant>"+ เพิ่มผู้ช่วย"</button>
                </div>

                <div class="table-wrap">
                    <table>
                        <thead>
                            <tr>
                                <th>"ผู้ช่วย / ชื่อผู้ใช้"</th>
                                <th>"สถานะ"</th>
                                <th>"เพิ่มเมื่อ / เข้าใช้ล่าสุด"</th>
                                <th style="text-align:right;">"จัดการสิทธิ์"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || {
                                let list = state.get().admin_auth.assistants;
                                if list.is_empty() {
                                    view! {
                                        <tr>
                                            <td colspan="4" class="muted" style="text-align:center; padding: 14px;">
                                                "ยังไม่มีบัญชีผู้ช่วยผู้ดูแลระบบ"
                                            </td>
                                        </tr>
                                    }.into_view()
                                } else {
                                    list.into_iter().map(|a| {
                                        let u_toggle = a.username.clone();
                                        let u_del = a.username.clone();
                                        let n_toggle = a.display_name.clone();
                                        let n_del = a.display_name.clone();
                                        let enabled = a.enabled;
                                        let last_login = a
                                            .last_login_at
                                            .clone()
                                            .unwrap_or_else(|| "ยังไม่เคยเข้าสู่ระบบ".to_string());
                                        view! {
                                            <tr class=if enabled { "" } else { "row-suspended" }>
                                                <td>
                                                    <div class="date-main">{a.display_name}</div>
                                                    <div class="muted" style="font-size: 12px;">{"Username: "}{a.username}</div>
                                                </td>
                                                <td>
                                                    {if enabled {
                                                        view! { <span class="badge badge-ok">"เปิดใช้งาน"</span> }.into_view()
                                                    } else {
                                                        view! { <span class="badge badge-shift">"ระงับสิทธิ์"</span> }.into_view()
                                                    }}
                                                </td>
                                                <td class="date-iso" style="font-size: 12px;">
                                                    <div>{"เพิ่มเมื่อ: "}{a.created_at}</div>
                                                    <div class="muted">{"ล่าสุด: "}{last_login}</div>
                                                </td>
                                                <td class="action-cell">
                                                    <div class="action-btn-group">
                                                    <button
                                                        class="btn btn-sm"
                                                        on:click=move |_| {
                                                            let uname = u_toggle.clone();
                                                            if !enabled {
                                                                touch_admin_session();
                                                                let mut synced_state = None;
                                                                set_state.update(|st| {
                                                                    st.toggle_assistant_enabled(&uname, now_iso_bkk());
                                                                    save_state(st);
                                                                    synced_state = Some(st.clone());
                                                                });
                                                                on_toast.call("เปิดสิทธิ์ผู้ช่วยผู้ดูแลระบบแล้ว".to_string());
                                                                if let Some(st) = synced_state {
                                                                    auto_sync_if_configured(st, on_toast);
                                                                }
                                                            } else {
                                                                let uname_ok = uname.clone();
                                                                ask_confirm.call(ConfirmRequest {
                                                                    title: "ยืนยันการระงับสิทธิ์ผู้ช่วย".to_string(),
                                                                    message: format!(
                                                                        "ต้องการระงับสิทธิ์บัญชีผู้ช่วย \"{}\" ({}) ชั่วคราวหรือไม่?",
                                                                        n_toggle, uname
                                                                    ),
                                                                    confirm_label: "ยืนยันระงับสิทธิ์".to_string(),
                                                                    is_danger: true,
                                                                    on_confirm: Callback::new(move |_| {
                                                                        touch_admin_session();
                                                                        let mut synced_state = None;
                                                                        set_state.update(|st| {
                                                                            st.toggle_assistant_enabled(&uname_ok, now_iso_bkk());
                                                                            save_state(st);
                                                                            synced_state = Some(st.clone());
                                                                        });
                                                                        on_toast.call("ระงับสิทธิ์ผู้ช่วยผู้ดูแลระบบแล้ว".to_string());
                                                                        if let Some(st) = synced_state {
                                                                            auto_sync_if_configured(st, on_toast);
                                                                        }
                                                                    }),
                                                                });
                                                            }
                                                        }
                                                    >{if enabled { "ระงับ" } else { "เปิดใช้" }}</button>
                                                    <button
                                                        class="btn btn-sm btn-danger"
                                                        on:click=move |_| {
                                                            let uname = u_del.clone();
                                                            let uname_ok = u_del.clone();
                                                            ask_confirm.call(ConfirmRequest {
                                                                title: "ยืนยันการลบบัญชีผู้ช่วย".to_string(),
                                                                message: format!(
                                                                    "ต้องการลบบัญชีผู้ช่วย \"{}\" ({}) ออกจากระบบถาวรหรือไม่?",
                                                                    n_del, uname
                                                                ),
                                                                confirm_label: "ยืนยันลบ".to_string(),
                                                                is_danger: true,
                                                                on_confirm: Callback::new(move |_| {
                                                                    touch_admin_session();
                                                                    let mut synced_state = None;
                                                                    set_state.update(|st| {
                                                                        st.remove_assistant(&uname_ok, now_iso_bkk());
                                                                        save_state(st);
                                                                        synced_state = Some(st.clone());
                                                                    });
                                                                    on_toast.call("ลบบัญชีผู้ช่วยผู้ดูแลระบบแล้ว".to_string());
                                                                    if let Some(st) = synced_state {
                                                                        auto_sync_if_configured(st, on_toast);
                                                                    }
                                                                }),
                                                            });
                                                        }
                                                    >"ลบ"</button>
                                                    </div>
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

            // Admin Device Management + Passkey & Biometrics Card
            <div class="card">
                <div class="controls-row" style="align-items: center; margin-bottom: 8px;">
                    <div>
                        <h2 class="card-title" style="margin: 0 0 2px;">"จัดการอุปกรณ์ผู้ดูแลระบบ (Admin Devices & Passkey)"</h2>
                        <div class="muted">
                            {move || {
                                let list = state.get().admin_auth.passkeys;
                                let active = list.iter().filter(|p| p.enabled).count();
                                format!("อุปกรณ์ที่เปิดใช้งานอยู่ {} จากทั้งหมด {} รายการ (ตรวจสอบลายเซ็นดิจิทัล Public Key ทุกครั้ง)", active, list.len())
                            }}
                        </div>
                    </div>
                    <div class="spacer"></div>
                    <button
                        class="btn btn-sm btn-soft"
                        disabled=move || pulling.get()
                        on:click=pull_from_github
                    >
                        {move || if pulling.get() { "กำลังซิงค์..." } else { "ซิงค์รายการอุปกรณ์จาก GitHub" }}
                    </button>
                </div>

                <p class="muted" style="margin-top: 4px; margin-bottom: 12px;">
                    "เฉพาะอุปกรณ์ที่มีกุญแจส่วนตัว (Private Key) ตรงกับ Public Key ที่ลงทะเบียนและมีสถานะ \"เปิดใช้งาน\" เท่านั้นจึงจะเข้าสู่ระบบได้ หากระงับหรือถอนสิทธิ์ อุปกรณ์นั้นจะถูกบล็อกทันทีทุกเครื่อง"
                </p>

                <div class="controls-row" style="margin-bottom: 14px;">
                    <div class="field" style="flex: 1;">
                        <label>"ชื่ออุปกรณ์ที่ต้องการอนุญาต"</label>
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
                            "+ ลงทะเบียนอุปกรณ์นี้ (Passkey / Biometrics)"
                        }}
                    </button>
                </div>

                <div class="table-wrap">
                    <table>
                        <thead>
                            <tr>
                                <th>"อุปกรณ์ / ความปลอดภัย"</th>
                                <th>"สถานะ"</th>
                                <th>"ลงทะเบียน / ใช้งานล่าสุด"</th>
                                <th style="text-align:right;">"จัดการสิทธิ์"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || {
                                let list = state.get().admin_auth.passkeys;
                                if list.is_empty() {
                                    view! {
                                        <tr>
                                            <td colspan="4" class="muted" style="text-align:center; padding: 14px;">
                                                "ยังไม่ได้ลงทะเบียนอุปกรณ์ Admin (Passkey / Biometrics)"
                                            </td>
                                        </tr>
                                    }.into_view()
                                } else {
                                    list.into_iter().map(|pk| {
                                        let pk_id_toggle = pk.id.clone();
                                        let pk_id_del = pk.id.clone();
                                        let pk_label_toggle = pk.label.clone();
                                        let pk_label_del = pk.label.clone();
                                        let enabled = pk.enabled;
                                        let has_spki = !pk.public_key_spki.is_empty();
                                        let dev_info = if pk.device_info.is_empty() {
                                            "ไม่ระบุระบบปฏิบัติการ".to_string()
                                        } else {
                                            pk.device_info.clone()
                                        };
                                        let last_used = pk
                                            .last_used_at
                                            .clone()
                                            .unwrap_or_else(|| "ยังไม่เคยใช้เข้าสู่ระบบ".to_string());
                                        view! {
                                            <tr class=if enabled { "" } else { "row-suspended" }>
                                                <td>
                                                    <div class="date-main">{pk.label}</div>
                                                    <div class="muted" style="font-size: 12px;">
                                                        {dev_info}
                                                        {" • "}
                                                        {if has_spki {
                                                            "ตรวจลายเซ็น Public Key"
                                                        } else {
                                                            "รุ่นเก่า (แนะนำลบแล้วลงทะเบียนใหม่)"
                                                        }}
                                                    </div>
                                                </td>
                                                <td>
                                                    {if enabled {
                                                        view! { <span class="badge badge-ok">"เปิดใช้งาน"</span> }.into_view()
                                                    } else {
                                                        view! { <span class="badge badge-shift">"ระงับสิทธิ์"</span> }.into_view()
                                                    }}
                                                </td>
                                                <td class="date-iso" style="font-size: 12px;">
                                                    <div>{"ลงทะเบียน: "}{pk.created_at}</div>
                                                    <div class="muted">{"ล่าสุด: "}{last_used}</div>
                                                </td>
                                                <td class="action-cell">
                                                    <div class="action-btn-group">
                                                    <button
                                                        class="btn btn-sm"
                                                        on:click=move |_| {
                                                            let pid = pk_id_toggle.clone();
                                                            if !enabled {
                                                                touch_admin_session();
                                                                let mut synced_state = None;
                                                                set_state.update(|st| {
                                                                    st.toggle_passkey_enabled(&pid, now_iso_bkk());
                                                                    save_state(st);
                                                                    synced_state = Some(st.clone());
                                                                });
                                                                on_toast.call("เปิดสิทธิ์อุปกรณ์แล้ว".to_string());
                                                                if let Some(st) = synced_state {
                                                                    auto_sync_if_configured(st, on_toast);
                                                                }
                                                            } else {
                                                                let pid_ok = pid.clone();
                                                                ask_confirm.call(ConfirmRequest {
                                                                    title: "ยืนยันการระงับสิทธิ์อุปกรณ์".to_string(),
                                                                    message: format!(
                                                                        "ต้องการระงับสิทธิ์เข้าสู่ระบบของอุปกรณ์ \"{}\" ชั่วคราวหรือไม่?",
                                                                        pk_label_toggle
                                                                    ),
                                                                    confirm_label: "ยืนยันระงับสิทธิ์".to_string(),
                                                                    is_danger: true,
                                                                    on_confirm: Callback::new(move |_| {
                                                                        touch_admin_session();
                                                                        let mut synced_state = None;
                                                                        set_state.update(|st| {
                                                                            st.toggle_passkey_enabled(&pid_ok, now_iso_bkk());
                                                                            save_state(st);
                                                                            synced_state = Some(st.clone());
                                                                        });
                                                                        on_toast.call("ระงับสิทธิ์อุปกรณ์แล้ว".to_string());
                                                                        if let Some(st) = synced_state {
                                                                            auto_sync_if_configured(st, on_toast);
                                                                        }
                                                                    }),
                                                                });
                                                            }
                                                        }
                                                    >
                                                        {if enabled { "ระงับ" } else { "เปิดใช้" }}
                                                    </button>
                                                    <button
                                                        class="btn btn-sm btn-danger"
                                                        on:click=move |_| {
                                                            let pid_ok = pk_id_del.clone();
                                                            ask_confirm.call(ConfirmRequest {
                                                                title: "ยืนยันการถอนสิทธิ์อุปกรณ์".to_string(),
                                                                message: format!(
                                                                    "ต้องการถอนสิทธิ์ Passkey ของอุปกรณ์ \"{}\" ออกจากระบบถาวรหรือไม่?",
                                                                    pk_label_del
                                                                ),
                                                                confirm_label: "ยืนยันถอนสิทธิ์".to_string(),
                                                                is_danger: true,
                                                                on_confirm: Callback::new(move |_| {
                                                                    touch_admin_session();
                                                                    let mut synced_state = None;
                                                                    set_state.update(|st| {
                                                                        st.remove_passkey(&pid_ok, now_iso_bkk());
                                                                        save_state(st);
                                                                        synced_state = Some(st.clone());
                                                                    });
                                                                    on_toast.call("ถอนสิทธิ์อุปกรณ์ออกแล้ว".to_string());
                                                                    if let Some(st) = synced_state {
                                                                        auto_sync_if_configured(st, on_toast);
                                                                    }
                                                                }),
                                                            });
                                                        }
                                                    >"ถอนสิทธิ์"</button>
                                                    </div>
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
                    "ทุกอุปกรณ์ (คอมพิวเตอร์และมือถือ) จะดึงข้อมูลล่าสุดจาก GitHub อัตโนมัติทันทีที่เปิดแอปและทุก 60 วินาที เมื่อกรอก GitHub Fine-Grained PAT ด้านล่างครั้งเดียว ระบบจะจำไว้ในเครื่องนี้ (ไม่หายเมื่อออกจากระบบหรือปิดแอป) และซิงค์ทุกการแก้ไขวันหยุด อุปกรณ์ Admin ผู้ช่วย หรือ 2FA ข้ามอุปกรณ์ให้อัตโนมัติ"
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

            // 1. Holiday Audit Log Card
            <div class="card">
                <div class="controls-row" style="align-items: center; margin-bottom: 10px;">
                    <h2 class="card-title" style="margin: 0;">"ประวัติการแก้ไขวันหยุด"</h2>
                    <div class="spacer"></div>
                    <span class="muted">
                        {move || {
                            let c = state.get().holiday_logs.iter().filter(|l| is_holiday_log(&l.action)).count();
                            format!("{c} รายการ")
                        }}
                    </span>
                </div>
                <div class="table-wrap log-table-scroll">
                    <table class="log-table">
                        <thead>
                            <tr>
                                <th>"เวลา"</th>
                                <th>"การกระทำ"</th>
                                <th>"รายละเอียด"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || {
                                let holiday_logs: Vec<_> = state
                                    .get()
                                    .holiday_logs
                                    .into_iter()
                                    .filter(|l| is_holiday_log(&l.action))
                                    .collect();
                                if holiday_logs.is_empty() {
                                    view! {
                                        <tr class="log-empty-row">
                                            <td colspan="3" class="muted" style="text-align:center; padding: 14px;">
                                                "ยังไม่มีประวัติการแก้ไขวันหยุด"
                                            </td>
                                        </tr>
                                    }.into_view()
                                } else {
                                    holiday_logs.into_iter().map(|log| view! {
                                        <tr>
                                            <td class="date-iso log-col-time">{log.timestamp}</td>
                                            <td class="log-col-action"><span class="badge badge-admin">{log.action}</span></td>
                                            <td class="log-col-detail">{log.detail}</td>
                                        </tr>
                                    }).collect_view()
                                }
                            }}
                        </tbody>
                    </table>
                </div>
            </div>

            // 2. System Audit Log Card
            <div class="card">
                <div class="controls-row" style="align-items: center; margin-bottom: 10px;">
                    <h2 class="card-title" style="margin: 0;">"ประวัติการแก้ไขระบบ"</h2>
                    <div class="spacer"></div>
                    <span class="muted">
                        {move || {
                            let c = state
                                .get()
                                .holiday_logs
                                .iter()
                                .filter(|l| !is_holiday_log(&l.action) && !is_login_log(&l.action))
                                .count();
                            format!("{c} รายการ")
                        }}
                    </span>
                </div>
                <div class="table-wrap log-table-scroll">
                    <table class="log-table">
                        <thead>
                            <tr>
                                <th>"เวลา"</th>
                                <th>"การกระทำ"</th>
                                <th>"รายละเอียด"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || {
                                let sys_logs: Vec<_> = state
                                    .get()
                                    .holiday_logs
                                    .into_iter()
                                    .filter(|l| !is_holiday_log(&l.action) && !is_login_log(&l.action))
                                    .collect();
                                if sys_logs.is_empty() {
                                    view! {
                                        <tr class="log-empty-row">
                                            <td colspan="3" class="muted" style="text-align:center; padding: 14px;">
                                                "ยังไม่มีประวัติการแก้ไขระบบ"
                                            </td>
                                        </tr>
                                    }.into_view()
                                } else {
                                    sys_logs.into_iter().map(|log| view! {
                                        <tr>
                                            <td class="date-iso log-col-time">{log.timestamp}</td>
                                            <td class="log-col-action"><span class="badge badge-shift">{log.action}</span></td>
                                            <td class="log-col-detail">{log.detail}</td>
                                        </tr>
                                    }).collect_view()
                                }
                            }}
                        </tbody>
                    </table>
                </div>
            </div>

            // 3. Admin Login History Card
            <div class="card">
                <div class="controls-row" style="align-items: center; margin-bottom: 10px;">
                    <h2 class="card-title" style="margin: 0;">"ประวัติการเข้าสู่ระบบ"</h2>
                    <div class="spacer"></div>
                    <span class="muted">
                        {move || {
                            let c = state.get().holiday_logs.iter().filter(|l| is_login_log(&l.action)).count();
                            format!("{c} รายการ")
                        }}
                    </span>
                </div>
                <div class="table-wrap log-table-scroll">
                    <table class="log-table">
                        <thead>
                            <tr>
                                <th>"เวลา"</th>
                                <th>"วิธีเข้าสู่ระบบ"</th>
                                <th>"รายละเอียด"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || {
                                let login_logs: Vec<_> = state
                                    .get()
                                    .holiday_logs
                                    .into_iter()
                                    .filter(|l| is_login_log(&l.action))
                                    .collect();
                                if login_logs.is_empty() {
                                    view! {
                                        <tr class="log-empty-row">
                                            <td colspan="3" class="muted" style="text-align:center; padding: 14px;">
                                                "ยังไม่มีประวัติการเข้าสู่ระบบ"
                                            </td>
                                        </tr>
                                    }.into_view()
                                } else {
                                    login_logs.into_iter().map(|log| view! {
                                        <tr>
                                            <td class="date-iso log-col-time">{log.timestamp}</td>
                                            <td class="log-col-action"><span class="badge badge-ok">{log.action}</span></td>
                                            <td class="log-col-detail">{log.detail}</td>
                                        </tr>
                                    }).collect_view()
                                }
                            }}
                        </tbody>
                    </table>
                </div>
            </div>
        })}
    }
}
