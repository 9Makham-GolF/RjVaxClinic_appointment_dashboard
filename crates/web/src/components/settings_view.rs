use crate::components::confirm_modal::ConfirmRequest;
use crate::components::password_input::PasswordInput;
use crate::storage::{
    clear_gh_token, copy_text, load_gh_token, now_unix_secs, save_gh_token, save_state,
    touch_admin_session, AuthSession,
};
use crate::sync::{
    auto_sync_if_configured, fetch_remote_state, push_state_to_github, DEFAULT_GH_OWNER,
    DEFAULT_GH_REPO,
};
use crate::webauthn::{
    build_totp_uri, generate_random_totp_secret, is_webauthn_supported, register_admin_passkey,
    register_passkey_for_user, render_qr_svg,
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

#[derive(Clone, PartialEq, Eq)]
enum RenameTarget {
    Assistant(String),
    Passkey(String),
    AssistantPasskey(String, String),
}

#[component]
pub fn SettingsView(
    state: ReadSignal<ClinicState>,
    set_state: WriteSignal<ClinicState>,
    is_admin: ReadSignal<bool>,
    auth_session: ReadSignal<AuthSession>,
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

    // In-app Rename Modal & Mobile Entity Detail Pop-up signals
    let (rename_target, set_rename_target) = create_signal(Option::<RenameTarget>::None);
    let (rename_input, set_rename_input) = create_signal(String::new());
    let (mobile_asst_modal, set_mobile_asst_modal) = create_signal(Option::<String>::None);
    let (mobile_pk_modal, set_mobile_pk_modal) = create_signal(Option::<String>::None);
    let (my_pk_label, set_my_pk_label) = create_signal(String::new());
    let (my_pk_busy, set_my_pk_busy) = create_signal(false);

    let submit_rename = move |_| {
        let Some(target) = rename_target.get() else {
            return;
        };
        let new_val = rename_input.get().trim().to_string();
        if new_val.is_empty() {
            on_toast.call("กรุณากรอกชื่อใหม่".to_string());
            return;
        }
        touch_admin_session();
        let mut res = Ok(());
        let mut synced_state = None;
        set_state.update(|st| {
            res = match &target {
                RenameTarget::Assistant(u) => st.rename_assistant(u, &new_val, now_iso_bkk()),
                RenameTarget::Passkey(id) => st.rename_passkey(id, &new_val, now_iso_bkk()),
                RenameTarget::AssistantPasskey(u, id) => {
                    let actor = auth_session.get().actor_label();
                    st.rename_assistant_passkey(u, id, &new_val, &actor, now_iso_bkk())
                }
            };
            if res.is_ok() {
                save_state(st);
                synced_state = Some(st.clone());
            }
        });
        match res {
            Ok(()) => {
                set_rename_target.set(None);
                set_rename_input.set(String::new());
                on_toast.call("บันทึกชื่อใหม่เรียบร้อยแล้ว".to_string());
                if let Some(st) = synced_state {
                    auto_sync_if_configured(st, on_toast);
                }
            }
            Err(e) => on_toast.call(e.to_string()),
        }
    };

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


        {move || match auth_session.get() {
            AuthSession::Assistant { username, display_name } => {
                let u_reg = username.clone();
                let d_reg = display_name.clone();
                let u_list = username.clone();
                let u_title = display_name.clone();
                let u_badge = username.clone();

                let register_my_biometrics = move |_| {
                    if !is_webauthn_supported() {
                        on_toast.call("เบราว์เซอร์หรืออุปกรณ์นี้ไม่รองรับ Passkey / Biometrics".to_string());
                        return;
                    }
                    touch_admin_session();
                    set_my_pk_busy.set(true);
                    let lbl = my_pk_label.get().trim().to_string();
                    let cur_st = state.get();
                    let mut existing_ids: Vec<String> = cur_st
                        .admin_auth
                        .passkeys
                        .iter()
                        .map(|p| p.id.clone())
                        .collect();
                    for a in &cur_st.admin_auth.assistants {
                        for p in &a.passkeys {
                            existing_ids.push(p.id.clone());
                        }
                    }
                    let uname = u_reg.clone();
                    let dname = format!("{d_reg} (ผู้ช่วย RJ.VaxClinic)");
                    spawn_local(async move {
                        match register_passkey_for_user(&uname, &dname, &existing_ids).await {
                            Ok(reg) => {
                                let mut res = Ok(());
                                let mut synced_state = None;
                                set_state.update(|st| {
                                    res = st.add_assistant_passkey(
                                        &uname,
                                        reg.id.clone(),
                                        &lbl,
                                        reg.public_key_spki.clone(),
                                        reg.alg,
                                        &reg.device_info,
                                        now_iso_bkk(),
                                    );
                                    if res.is_ok() {
                                        save_state(st);
                                        synced_state = Some(st.clone());
                                    }
                                });
                                match res {
                                    Ok(()) => {
                                        set_my_pk_label.set(String::new());
                                        on_toast.call("ลงทะเบียน Biometrics สำเร็จ ครั้งหน้าเข้าสู่ระบบด้วยการสแกนนิ้ว/ใบหน้าได้ทันที".to_string());
                                        if let Some(st) = synced_state {
                                            auto_sync_if_configured(st, on_toast);
                                        }
                                    }
                                    Err(e) => on_toast.call(e.to_string()),
                                }
                            }
                            Err(e) => on_toast.call(e),
                        }
                        set_my_pk_busy.set(false);
                    });
                };

                Some(view! {
                    <div class="card">
                        <h2 class="card-title">{format!("อุปกรณ์ Biometrics / Passkey ของฉัน ({u_title})")}</h2>
                        <p class="muted" style="margin-top: 0;">
                            {format!("ลงทะเบียนสแกนนิ้วหรือใบหน้าเฉพาะบัญชี @{u_badge} (สูงสุด 5 เครื่อง) เพื่อเข้าสู่ระบบจัดการวันหยุดได้ทันทีโดยไม่ต้องพิมพ์รหัสผ่าน")}
                        </p>
                        <div class="controls-row" style="margin-bottom: 14px;">
                            <div class="field" style="flex: 1;">
                                <label>"ชื่ออุปกรณ์นี้ (ไม่บังคับ)"</label>
                                <input
                                    type="text"
                                    maxlength="60"
                                    placeholder="เช่น มือถือของฉัน หรือ คอมฯ โต๊ะคัดกรอง"
                                    prop:value=my_pk_label
                                    on:input=move |ev| set_my_pk_label.set(event_target_value(&ev))
                                />
                            </div>
                            <button
                                type="button"
                                class="btn btn-primary"
                                disabled=move || my_pk_busy.get()
                                on:click=register_my_biometrics
                            >
                                {move || if my_pk_busy.get() { "กำลังยืนยัน Biometrics..." } else { "+ ลงทะเบียน Biometrics เครื่องนี้" }}
                            </button>
                        </div>

                        <div style="display: flex; flex-direction: column; gap: 8px;">
                            {move || {
                                let pks = state
                                    .get()
                                    .admin_auth
                                    .assistants
                                    .into_iter()
                                    .find(|a| a.username == u_list)
                                    .map(|a| a.passkeys)
                                    .unwrap_or_default();
                                if pks.is_empty() {
                                    view! {
                                        <div class="mobile-entity-empty muted">
                                            "ยังไม่ได้ลงทะเบียน Biometrics สำหรับบัญชีของคุณ"
                                        </div>
                                    }.into_view()
                                } else {
                                    pks.into_iter().map(|pk| {
                                        let u_ren = u_list.clone();
                                        let id_ren = pk.id.clone();
                                        let lbl_ren = pk.label.clone();
                                        let u_tog = u_list.clone();
                                        let id_tog = pk.id.clone();
                                        let lbl_tog = pk.label.clone();
                                        let u_del = u_list.clone();
                                        let id_del = pk.id.clone();
                                        let lbl_del = pk.label.clone();
                                        let enabled = pk.enabled;
                                        let last_used = pk.last_used_at.clone().unwrap_or_else(|| "ยังไม่เคยใช้งาน".to_string());
                                        view! {
                                            <div class="detail-meta-list" style="margin: 0;">
                                                <div class="detail-meta-row">
                                                    <div class="name-edit-row">
                                                        <strong>{pk.label}</strong>
                                                        <button
                                                            type="button"
                                                            class="btn-icon-edit"
                                                            title="แก้ไขชื่ออุปกรณ์"
                                                            aria-label="แก้ไขชื่ออุปกรณ์"
                                                            on:click=move |_| {
                                                                set_rename_input.set(lbl_ren.clone());
                                                                set_rename_target.set(Some(RenameTarget::AssistantPasskey(u_ren.clone(), id_ren.clone())));
                                                            }
                                                        >
                                                            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                                                <path d="M12 20h9"/>
                                                                <path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/>
                                                            </svg>
                                                        </button>
                                                    </div>
                                                    {if enabled {
                                                        view! { <span class="badge badge-ok">"เปิดใช้งาน"</span> }.into_view()
                                                    } else {
                                                        view! { <span class="badge badge-shift">"ระงับสิทธิ์"</span> }.into_view()
                                                    }}
                                                </div>
                                                <div class="muted" style="font-size: 12px;">
                                                    {pk.device_info}{" • ล่าสุด: "}{last_used}
                                                </div>
                                                <div style="display: flex; gap: 8px; margin-top: 4px; flex-wrap: wrap;">
                                                    <button
                                                        type="button"
                                                        class="btn btn-sm"
                                                        on:click=move |_| {
                                                            let u = u_tog.clone();
                                                            let pid = id_tog.clone();
                                                            if !enabled {
                                                                touch_admin_session();
                                                                let mut synced_state = None;
                                                                set_state.update(|st| {
                                                                    st.toggle_assistant_passkey_enabled(&u, &pid, &u, now_iso_bkk());
                                                                    save_state(st);
                                                                    synced_state = Some(st.clone());
                                                                });
                                                                on_toast.call("เปิดสิทธิ์อุปกรณ์ Biometrics แล้ว".to_string());
                                                                if let Some(st) = synced_state {
                                                                    auto_sync_if_configured(st, on_toast);
                                                                }
                                                            } else {
                                                                let u_ok = u.clone();
                                                                let pid_ok = pid.clone();
                                                                ask_confirm.call(ConfirmRequest {
                                                                    title: "ยืนยันการระงับสิทธิ์อุปกรณ์".to_string(),
                                                                    message: format!("ต้องการระงับสิทธิ์ Biometrics ของอุปกรณ์ \"{}\" ชั่วคราวหรือไม่?", lbl_tog),
                                                                    confirm_label: "ยืนยันระงับสิทธิ์".to_string(),
                                                                    is_danger: true,
                                                                    on_confirm: Callback::new(move |_| {
                                                                        touch_admin_session();
                                                                        let mut synced_state = None;
                                                                        set_state.update(|st| {
                                                                            st.toggle_assistant_passkey_enabled(&u_ok, &pid_ok, &u_ok, now_iso_bkk());
                                                                            save_state(st);
                                                                            synced_state = Some(st.clone());
                                                                        });
                                                                        on_toast.call("ระงับสิทธิ์อุปกรณ์ Biometrics แล้ว".to_string());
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
                                                        type="button"
                                                        class="btn btn-sm btn-danger"
                                                        on:click=move |_| {
                                                            let u_ok = u_del.clone();
                                                            let pid_ok = id_del.clone();
                                                            ask_confirm.call(ConfirmRequest {
                                                                title: "ยืนยันการถอนสิทธิ์อุปกรณ์".to_string(),
                                                                message: format!("ต้องการถอนสิทธิ์ Biometrics ของอุปกรณ์ \"{}\" ออกจากบัญชีของคุณถาวรหรือไม่?", lbl_del),
                                                                confirm_label: "ยืนยันถอนสิทธิ์".to_string(),
                                                                is_danger: true,
                                                                on_confirm: Callback::new(move |_| {
                                                                    touch_admin_session();
                                                                    let mut synced_state = None;
                                                                    set_state.update(|st| {
                                                                        st.remove_assistant_passkey(&u_ok, &pid_ok, &u_ok, now_iso_bkk());
                                                                        save_state(st);
                                                                        synced_state = Some(st.clone());
                                                                    });
                                                                    on_toast.call("ถอนสิทธิ์อุปกรณ์ Biometrics แล้ว".to_string());
                                                                    if let Some(st) = synced_state {
                                                                        auto_sync_if_configured(st, on_toast);
                                                                    }
                                                                }),
                                                            });
                                                        }
                                                    >"ถอนสิทธิ์"</button>
                                                </div>
                                            </div>
                                        }
                                    }).collect_view()
                                }
                            }}
                        </div>
                    </div>
                })
            }
            _ => None,
        }}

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
                        <PasswordInput
                            value=asst_pw
                            on_input=Callback::new(move |v| set_asst_pw.set(v))
                            placeholder="ตั้งรหัสผ่านให้ผู้ช่วย"
                            autocomplete="new-password"
                        />
                    </div>
                    <button class="btn btn-primary" on:click=add_assistant>"+ เพิ่มผู้ช่วย"</button>
                </div>

                <div class="table-wrap desktop-only-table">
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
                                        let u_rename = a.username.clone();
                                        let n_rename = a.display_name.clone();
                                        let enabled = a.enabled;
                                        let last_login = a
                                            .last_login_at
                                            .clone()
                                            .unwrap_or_else(|| "ยังไม่เคยเข้าสู่ระบบ".to_string());
                                        view! {
                                            <tr class=if enabled { "" } else { "row-suspended" }>
                                                <td>
                                                    <div class="name-edit-row">
                                                        <span class="date-main">{a.display_name}</span>
                                                        <button
                                                            type="button"
                                                            class="btn-icon-edit"
                                                            title="แก้ไขชื่อผู้ช่วย"
                                                            aria-label="แก้ไขชื่อผู้ช่วย"
                                                            on:click=move |_| {
                                                                set_rename_input.set(n_rename.clone());
                                                                set_rename_target.set(Some(RenameTarget::Assistant(u_rename.clone())));
                                                            }
                                                        >
                                                            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                                                <path d="M12 20h9"/>
                                                                <path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/>
                                                            </svg>
                                                        </button>
                                                    </div>
                                                    <div class="muted" style="font-size: 12px;">
                                                        {"Username: "}{a.username}
                                                        {" • Biometrics: "}{a.passkeys.len()}{" อุปกรณ์"}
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

                // Mobile Button-Card List for Assistant Admins (opens Detail & Manage Pop-up)
                <div class="mobile-entity-list">
                    {move || {
                        let list = state.get().admin_auth.assistants;
                        if list.is_empty() {
                            view! {
                                <div class="mobile-entity-empty muted">"ยังไม่มีบัญชีผู้ช่วยผู้ดูแลระบบ"</div>
                            }.into_view()
                        } else {
                            list.into_iter().map(|a| {
                                let uname_open = a.username.clone();
                                let enabled = a.enabled;
                                let btn_cls = if enabled { "mobile-entity-btn" } else { "mobile-entity-btn suspended" };
                                view! {
                                    <button
                                        type="button"
                                        class=btn_cls
                                        on:click=move |_| set_mobile_asst_modal.set(Some(uname_open.clone()))
                                    >
                                        <div class="mobile-entity-main">
                                            <div class="mobile-entity-title">{a.display_name}</div>
                                            <div class="mobile-entity-sub">{"@"}{a.username}</div>
                                        </div>
                                        <div class="mobile-entity-right">
                                            {if enabled {
                                                view! { <span class="badge badge-ok">"เปิดใช้งาน"</span> }.into_view()
                                            } else {
                                                view! { <span class="badge badge-shift">"ระงับสิทธิ์"</span> }.into_view()
                                            }}
                                            <span class="mobile-entity-chevron" aria-hidden="true">"›"</span>
                                        </div>
                                    </button>
                                }
                            }).collect_view()
                        }
                    }}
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

                <div class="table-wrap desktop-only-table">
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
                                        let pk_id_rename = pk.id.clone();
                                        let pk_label_rename = pk.label.clone();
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
                                                    <div class="name-edit-row">
                                                        <span class="date-main">{pk.label}</span>
                                                        <button
                                                            type="button"
                                                            class="btn-icon-edit"
                                                            title="แก้ไขชื่ออุปกรณ์"
                                                            aria-label="แก้ไขชื่ออุปกรณ์"
                                                            on:click=move |_| {
                                                                set_rename_input.set(pk_label_rename.clone());
                                                                set_rename_target.set(Some(RenameTarget::Passkey(pk_id_rename.clone())));
                                                            }
                                                        >
                                                            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                                                <path d="M12 20h9"/>
                                                                <path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/>
                                                            </svg>
                                                        </button>
                                                    </div>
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

                // Mobile Button-Card List for Passkey Admin Devices (opens Detail & Manage Pop-up)
                <div class="mobile-entity-list">
                    {move || {
                        let list = state.get().admin_auth.passkeys;
                        if list.is_empty() {
                            view! {
                                <div class="mobile-entity-empty muted">"ยังไม่ได้ลงทะเบียนอุปกรณ์ Admin (Passkey / Biometrics)"</div>
                            }.into_view()
                        } else {
                            list.into_iter().map(|pk| {
                                let pk_open = pk.id.clone();
                                let enabled = pk.enabled;
                                let dev_sub = if pk.device_info.is_empty() {
                                    "อุปกรณ์ Admin (Passkey)".to_string()
                                } else {
                                    pk.device_info.clone()
                                };
                                let btn_cls = if enabled { "mobile-entity-btn" } else { "mobile-entity-btn suspended" };
                                view! {
                                    <button
                                        type="button"
                                        class=btn_cls
                                        on:click=move |_| set_mobile_pk_modal.set(Some(pk_open.clone()))
                                    >
                                        <div class="mobile-entity-main">
                                            <div class="mobile-entity-title">{pk.label}</div>
                                            <div class="mobile-entity-sub">{dev_sub}</div>
                                        </div>
                                        <div class="mobile-entity-right">
                                            {if enabled {
                                                view! { <span class="badge badge-ok">"เปิดใช้งาน"</span> }.into_view()
                                            } else {
                                                view! { <span class="badge badge-shift">"ระงับสิทธิ์"</span> }.into_view()
                                            }}
                                            <span class="mobile-entity-chevron" aria-hidden="true">"›"</span>
                                        </div>
                                    </button>
                                }
                            }).collect_view()
                        }
                    }}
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
                        <PasswordInput
                            value=new_pw
                            on_input=Callback::new(move |v| set_new_pw.set(v))
                            placeholder="กรอกรหัสผ่านใหม่"
                            autocomplete="new-password"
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
                        <PasswordInput
                            value=gh_token
                            on_input=Callback::new(move |v: String| {
                                set_gh_token.set(v.clone());
                                save_gh_token(&v);
                            })
                            placeholder="github_pat_..."
                            autocomplete="off"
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

            // Mobile Detail & Manage Pop-up: Assistant Admin
            {move || mobile_asst_modal.get().and_then(|uname| {
                let st = state.get();
                st.admin_auth.assistants.into_iter().find(|a| a.username == uname)
            }).map(|a| {
                let u_ren = a.username.clone();
                let n_ren = a.display_name.clone();
                let u_tog = a.username.clone();
                let n_tog = a.display_name.clone();
                let u_del = a.username.clone();
                let n_del = a.display_name.clone();
                let u_clr = a.username.clone();
                let n_clr = a.display_name.clone();
                let pk_count = a.passkeys.len();
                let enabled = a.enabled;
                let last_login = a.last_login_at.clone().unwrap_or_else(|| "ยังไม่เคยเข้าสู่ระบบ".to_string());
                view! {
                    <div class="modal-backdrop" on:click=move |_| set_mobile_asst_modal.set(None)>
                        <div class="modal-card" on:click=move |ev| ev.stop_propagation()>
                            <div class="name-edit-row" style="margin-bottom: 6px;">
                                <h2 style="margin: 0; font-size: 18px;">{a.display_name}</h2>
                                <button
                                    type="button"
                                    class="btn-icon-edit"
                                    title="แก้ไขชื่อผู้ช่วย"
                                    aria-label="แก้ไขชื่อผู้ช่วย"
                                    on:click=move |_| {
                                        set_rename_input.set(n_ren.clone());
                                        set_rename_target.set(Some(RenameTarget::Assistant(u_ren.clone())));
                                    }
                                >
                                    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                        <path d="M12 20h9"/>
                                        <path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/>
                                    </svg>
                                </button>
                            </div>
                            <div class="detail-meta-list">
                                <div class="detail-meta-row">
                                    <span class="muted">"Username"</span>
                                    <strong>{a.username}</strong>
                                </div>
                                <div class="detail-meta-row">
                                    <span class="muted">"สถานะ"</span>
                                    {if enabled {
                                        view! { <span class="badge badge-ok">"เปิดใช้งาน"</span> }.into_view()
                                    } else {
                                        view! { <span class="badge badge-shift">"ระงับสิทธิ์"</span> }.into_view()
                                    }}
                                </div>
                                <div class="detail-meta-row">
                                    <span class="muted">"เพิ่มเมื่อ"</span>
                                    <span class="date-iso">{a.created_at}</span>
                                </div>
                                <div class="detail-meta-row">
                                    <span class="muted">"Biometrics"</span>
                                    <span>{format!("{} อุปกรณ์", a.passkeys.len())}</span>
                                </div>
                                <div class="detail-meta-row">
                                    <span class="muted">"เข้าใช้ล่าสุด"</span>
                                    <span class="date-iso">{last_login}</span>
                                </div>
                            </div>
                            <div class="modal-action-stack">
                                <button
                                    type="button"
                                    class="btn"
                                    on:click=move |_| {
                                        let uname = u_tog.clone();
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
                                                    n_tog, uname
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
                                >
                                    {if enabled { "ระงับสิทธิ์ชั่วคราว" } else { "เปิดใช้งานสิทธิ์" }}
                                </button>
                                <button
                                    type="button"
                                    class="btn btn-danger"
                                    on:click=move |_| {
                                        let uname_ok = u_del.clone();
                                        ask_confirm.call(ConfirmRequest {
                                            title: "ยืนยันการลบบัญชีผู้ช่วย".to_string(),
                                            message: format!(
                                                "ต้องการลบบัญชีผู้ช่วย \"{}\" ({}) ออกจากระบบถาวรหรือไม่?",
                                                n_del, u_del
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
                                                set_mobile_asst_modal.set(None);
                                                on_toast.call("ลบบัญชีผู้ช่วยผู้ดูแลระบบแล้ว".to_string());
                                                if let Some(st) = synced_state {
                                                    auto_sync_if_configured(st, on_toast);
                                                }
                                            }),
                                        });
                                    }
                                >"ลบบัญชีผู้ช่วย"</button>
                                {(pk_count > 0).then(|| view! {
                                    <button
                                        type="button"
                                        class="btn btn-sm"
                                        on:click=move |_| {
                                            let uname_ok = u_clr.clone();
                                            ask_confirm.call(ConfirmRequest {
                                                title: "ยืนยันการล้าง Biometrics ผู้ช่วย".to_string(),
                                                message: format!(
                                                    "ต้องการล้างอุปกรณ์ Biometrics ทั้งหมด ({} อุปกรณ์) ของผู้ช่วย \"{}\" หรือไม่?",
                                                    pk_count, n_clr
                                                ),
                                                confirm_label: "ยืนยันล้าง Biometrics".to_string(),
                                                is_danger: true,
                                                on_confirm: Callback::new(move |_| {
                                                    touch_admin_session();
                                                    let mut synced_state = None;
                                                    set_state.update(|st| {
                                                        st.clear_assistant_passkeys(&uname_ok, now_iso_bkk());
                                                        save_state(st);
                                                        synced_state = Some(st.clone());
                                                    });
                                                    on_toast.call("ล้าง Biometrics ของผู้ช่วยแล้ว".to_string());
                                                    if let Some(st) = synced_state {
                                                        auto_sync_if_configured(st, on_toast);
                                                    }
                                                }),
                                            });
                                        }
                                    >"ล้าง Biometrics ทั้งหมดของผู้ช่วย"</button>
                                })}
                                <button
                                    type="button"
                                    class="btn btn-soft"
                                    on:click=move |_| set_mobile_asst_modal.set(None)
                                >"ปิด"</button>
                            </div>
                        </div>
                    </div>
                }
            })}

            // Mobile Detail & Manage Pop-up: Passkey Admin Device
            {move || mobile_pk_modal.get().and_then(|pid| {
                let st = state.get();
                st.admin_auth.passkeys.into_iter().find(|p| p.id == pid)
            }).map(|pk| {
                let id_ren = pk.id.clone();
                let lbl_ren = pk.label.clone();
                let id_tog = pk.id.clone();
                let lbl_tog = pk.label.clone();
                let id_del = pk.id.clone();
                let lbl_del = pk.label.clone();
                let enabled = pk.enabled;
                let has_spki = !pk.public_key_spki.is_empty();
                let dev_info = if pk.device_info.is_empty() {
                    "ไม่ระบุระบบปฏิบัติการ".to_string()
                } else {
                    pk.device_info.clone()
                };
                let last_used = pk.last_used_at.clone().unwrap_or_else(|| "ยังไม่เคยใช้เข้าสู่ระบบ".to_string());
                view! {
                    <div class="modal-backdrop" on:click=move |_| set_mobile_pk_modal.set(None)>
                        <div class="modal-card" on:click=move |ev| ev.stop_propagation()>
                            <div class="name-edit-row" style="margin-bottom: 6px;">
                                <h2 style="margin: 0; font-size: 18px;">{pk.label}</h2>
                                <button
                                    type="button"
                                    class="btn-icon-edit"
                                    title="แก้ไขชื่ออุปกรณ์"
                                    aria-label="แก้ไขชื่ออุปกรณ์"
                                    on:click=move |_| {
                                        set_rename_input.set(lbl_ren.clone());
                                        set_rename_target.set(Some(RenameTarget::Passkey(id_ren.clone())));
                                    }
                                >
                                    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                        <path d="M12 20h9"/>
                                        <path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/>
                                    </svg>
                                </button>
                            </div>
                            <div class="detail-meta-list">
                                <div class="detail-meta-row">
                                    <span class="muted">"อุปกรณ์"</span>
                                    <span>{dev_info}</span>
                                </div>
                                <div class="detail-meta-row">
                                    <span class="muted">"ความปลอดภัย"</span>
                                    <span>{if has_spki { "ตรวจลายเซ็น Public Key" } else { "รุ่นเก่า (แนะนำลบลงทะเบียนใหม่)" }}</span>
                                </div>
                                <div class="detail-meta-row">
                                    <span class="muted">"สถานะ"</span>
                                    {if enabled {
                                        view! { <span class="badge badge-ok">"เปิดใช้งาน"</span> }.into_view()
                                    } else {
                                        view! { <span class="badge badge-shift">"ระงับสิทธิ์"</span> }.into_view()
                                    }}
                                </div>
                                <div class="detail-meta-row">
                                    <span class="muted">"ลงทะเบียน"</span>
                                    <span class="date-iso">{pk.created_at}</span>
                                </div>
                                <div class="detail-meta-row">
                                    <span class="muted">"ใช้งานล่าสุด"</span>
                                    <span class="date-iso">{last_used}</span>
                                </div>
                            </div>
                            <div class="modal-action-stack">
                                <button
                                    type="button"
                                    class="btn"
                                    on:click=move |_| {
                                        let pid = id_tog.clone();
                                        if !enabled {
                                            touch_admin_session();
                                            let mut synced_state = None;
                                            set_state.update(|st| {
                                                st.toggle_passkey_enabled(&pid, now_iso_bkk());
                                                save_state(st);
                                                synced_state = Some(st.clone());
                                            });
                                            on_toast.call("เปิดสิทธิ์อุปกรณ์ Admin แล้ว".to_string());
                                            if let Some(st) = synced_state {
                                                auto_sync_if_configured(st, on_toast);
                                            }
                                        } else {
                                            let pid_ok = pid.clone();
                                            ask_confirm.call(ConfirmRequest {
                                                title: "ยืนยันการระงับสิทธิ์อุปกรณ์".to_string(),
                                                message: format!(
                                                    "ต้องการระงับสิทธิ์ Passkey ของอุปกรณ์ \"{}\" ชั่วคราวหรือไม่?",
                                                    lbl_tog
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
                                                    on_toast.call("ระงับสิทธิ์อุปกรณ์ Admin แล้ว".to_string());
                                                    if let Some(st) = synced_state {
                                                        auto_sync_if_configured(st, on_toast);
                                                    }
                                                }),
                                            });
                                        }
                                    }
                                >
                                    {if enabled { "ระงับสิทธิ์ชั่วคราว" } else { "เปิดใช้งานสิทธิ์" }}
                                </button>
                                <button
                                    type="button"
                                    class="btn btn-danger"
                                    on:click=move |_| {
                                        let pid_ok = id_del.clone();
                                        ask_confirm.call(ConfirmRequest {
                                            title: "ยืนยันการถอนสิทธิ์อุปกรณ์".to_string(),
                                            message: format!(
                                                "ต้องการถอนสิทธิ์ Passkey ของอุปกรณ์ \"{}\" ออกจากระบบถาวรหรือไม่?",
                                                lbl_del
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
                                                set_mobile_pk_modal.set(None);
                                                on_toast.call("ถอนสิทธิ์อุปกรณ์ออกแล้ว".to_string());
                                                if let Some(st) = synced_state {
                                                    auto_sync_if_configured(st, on_toast);
                                                }
                                            }),
                                        });
                                    }
                                >"ถอนสิทธิ์อุปกรณ์"</button>
                                <button
                                    type="button"
                                    class="btn btn-soft"
                                    on:click=move |_| set_mobile_pk_modal.set(None)
                                >"ปิด"</button>
                            </div>
                        </div>
                    </div>
                }
            })}

        })}

            // In-App Rename Modal (overlays above tables and mobile detail modals)
            {move || rename_target.get().map(|target| {
                let title = match target {
                    RenameTarget::Assistant(_) => "แก้ไขชื่อผู้ช่วยผู้ดูแลระบบ",
                    RenameTarget::Passkey(_) => "แก้ไขชื่ออุปกรณ์ผู้ดูแลระบบ",
                    RenameTarget::AssistantPasskey(_, _) => "แก้ไขชื่ออุปกรณ์ Biometrics ของฉัน",
                };
                view! {
                    <div class="modal-backdrop modal-layer-top" on:click=move |_| set_rename_target.set(None)>
                        <div class="modal-card" on:click=move |ev| ev.stop_propagation()>
                            <h2 style="margin: 0 0 10px; font-size: 18px;">{title}</h2>
                            <div class="field" style="margin-bottom: 16px;">
                                <label>"ชื่อใหม่ (ไม่เกิน 60 ตัวอักษร)"</label>
                                <input
                                    type="text"
                                    maxlength="60"
                                    placeholder="กรอกชื่อใหม่"
                                    prop:value=rename_input
                                    on:input=move |ev| set_rename_input.set(event_target_value(&ev))
                                />
                            </div>
                            <div style="display: flex; gap: 8px; justify-content: flex-end;">
                                <button
                                    type="button"
                                    class="btn"
                                    on:click=move |_| set_rename_target.set(None)
                                >"ยกเลิก"</button>
                                <button
                                    type="button"
                                    class="btn btn-primary"
                                    on:click=submit_rename
                                >"บันทึกชื่อ"</button>
                            </div>
                        </div>
                    </div>
                }
            })}
    }
}
