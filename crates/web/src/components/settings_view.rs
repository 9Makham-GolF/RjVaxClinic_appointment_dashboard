use crate::storage::{
    copy_text, load_gh_token, save_gh_token, save_state, touch_admin_session,
};
use crate::sync::{
    auto_sync_if_configured, push_state_to_github, DEFAULT_GH_OWNER, DEFAULT_GH_REPO,
};
use leptos::*;
use rjvax_core::{hash_password, validate_password_strength, ClinicState};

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

    let export_json = move |_| {
        if let Ok(raw) = state.get().to_json_pretty() {
            copy_text(&raw);
            on_toast.call("คัดลอก clinic_state.json แล้ว".to_string());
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
                Ok(()) => on_toast.call("เปิด Auto-Sync และซิงค์ขึ้น GitHub สำเร็จแล้ว".to_string()),
                Err(e) => on_toast.call(e),
            }
            set_syncing.set(false);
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

    view! {
        <div class="card">
            <h2 class="card-title">"การตั้งค่าคลินิกและการเกลี่ยวันนัด"</h2>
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
                <button class="btn" on:click=export_json>"คัดลอก JSON (clinic_state.json)"</button>
            </div>
            {move || (!is_admin.get()).then(|| view! {
                <p class="muted" style="margin-top: 10px;">
                    "ปลดล็อกสิทธิ์ผู้ดูแลระบบเพื่อเปลี่ยนค่าเริ่มต้น เปิด Auto-Sync ข้ามอุปกรณ์ หรือตั้งค่าความปลอดภัย"
                </p>
            })}
        </div>

        {move || is_admin.get().then(|| view! {
            <div class="card">
                <h2 class="card-title">"Auto-Sync ข้ามอุปกรณ์ทั้งหมดอัตโนมัติ (Admin)"</h2>
                <p class="muted" style="margin-top: 0;">
                    "ทุกอุปกรณ์ (คอมพิวเตอร์และมือถือ) จะดึงข้อมูลล่าสุดอัตโนมัติทุก 60 วินาทีโดยไม่ต้องกดรีเฟรช เมื่อกรอก GitHub Fine-Grained PAT ด้านล่างไว้ในเซสชันนี้ ทุกการเพิ่ม/ลบวันหยุดหรือเปลี่ยนโหมดจะถูกซิงค์ขึ้น GitHub และอัปเดตทุกเครื่องโดยอัตโนมัติ"
                </p>
                <div class="controls-row">
                    <div class="field" style="flex: 1;">
                        <label>"GitHub Fine-Grained Personal Access Token (เก็บเฉพาะใน sessionStorage)"</label>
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
                </div>
            </div>

            <div class="card">
                <h2 class="card-title">"ความปลอดภัยบัญชีผู้ดูแลระบบ"</h2>
                <div class="controls-row">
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
                    <button
                        class="btn btn-soft"
                        on:click=move |_| {
                            touch_admin_session();
                            let mut enabled = false;
                            let mut synced_state = None;
                            set_state.update(|st| {
                                st.admin_auth.totp_enabled = !st.admin_auth.totp_enabled;
                                enabled = st.admin_auth.totp_enabled;
                                st.updated_at = now_iso_bkk();
                                save_state(st);
                                synced_state = Some(st.clone());
                            });
                            on_toast.call(if enabled {
                                "เปิดใช้งาน 2FA (Google Authenticator) แล้ว".to_string()
                            } else {
                                "ปิดใช้งาน 2FA แล้ว".to_string()
                            });
                            if let Some(st) = synced_state {
                                auto_sync_if_configured(st, on_toast);
                            }
                        }
                    >
                        {move || if state.get().admin_auth.totp_enabled { "2FA: เปิดใช้งานอยู่" } else { "2FA: ปิดอยู่ (คลิกเพื่อเปิด)" }}
                    </button>
                </div>
            </div>

            <div class="card">
                <h2 class="card-title">"ประวัติการแก้ไขวันหยุด (Audit Log)"</h2>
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
