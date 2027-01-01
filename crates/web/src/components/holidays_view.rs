use crate::components::confirm_modal::ConfirmRequest;
use crate::storage::{save_state, touch_admin_session, AuthSession};
use crate::sync::auto_sync_if_configured;
use chrono::NaiveDate;
use leptos::*;
use rjvax_core::{format_thai_date, list_all_holidays_for_year, ClinicState};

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

fn format_sync_timestamp(iso: &str) -> String {
    let date_part = iso.get(0..10).unwrap_or(iso);
    let time_part = iso.get(11..16).unwrap_or("");
    if let Ok(dt) = NaiveDate::parse_from_str(date_part, "%Y-%m-%d") {
        if !time_part.is_empty() {
            return format!("{} เวลา {} น.", format_thai_date(dt), time_part);
        }
        return format_thai_date(dt);
    }
    iso.to_string()
}

#[component]
pub fn HolidaysView(
    state: ReadSignal<ClinicState>,
    set_state: WriteSignal<ClinicState>,
    auth_session: ReadSignal<AuthSession>,
    on_open_admin: Callback<()>,
    ask_confirm: Callback<ConfirmRequest>,
    on_toast: Callback<String>,
) -> impl IntoView {
    let current_year = (js_sys::Date::new_0().get_full_year() as i32).clamp(2026, 2031);
    let (selected_year, set_selected_year) = create_signal(current_year);
    let (new_hol_date, set_new_hol_date) = create_signal(String::new());
    let (new_hol_name, set_new_hol_name) = create_signal(String::new());
    let (new_adhoc_date, set_new_adhoc_date) = create_signal(String::new());

    let can_edit = move || auth_session.get().can_edit_holidays();

    let holidays = move || list_all_holidays_for_year(selected_year.get(), &state.get());

    let adhoc_sorted = move || {
        let st = state.get();
        let mut list = st.adhoc_open_dates.clone();
        list.sort();
        list.into_iter()
            .map(|d| {
                let is_suspended = st.suspended_adhoc_dates.contains(&d);
                (d, is_suspended)
            })
            .collect::<Vec<_>>()
    };

    let add_holiday = move |_| {
        touch_admin_session();
        let actor = auth_session.get().actor_label();
        let d = new_hol_date.get();
        let n = new_hol_name.get();
        let mut res = Ok(());
        let mut synced_state = None;
        set_state.update(|st| {
            res = st.add_holiday_by(&d, &n, &actor, now_iso_bkk());
            if res.is_ok() {
                save_state(st);
                synced_state = Some(st.clone());
            }
        });
        match res {
            Ok(()) => {
                set_new_hol_date.set(String::new());
                set_new_hol_name.set(String::new());
                on_toast.call("เพิ่มวันหยุดเรียบร้อยแล้ว".to_string());
                if let Some(st) = synced_state {
                    auto_sync_if_configured(st, on_toast);
                }
            }
            Err(e) => on_toast.call(e.to_string()),
        }
    };

    let add_adhoc = move |_| {
        touch_admin_session();
        let actor = auth_session.get().actor_label();
        let d = new_adhoc_date.get();
        let mut res = Ok(());
        let mut synced_state = None;
        set_state.update(|st| {
            res = st.add_adhoc_open_by(&d, &actor, now_iso_bkk());
            if res.is_ok() {
                save_state(st);
                synced_state = Some(st.clone());
            }
        });
        match res {
            Ok(()) => {
                set_new_adhoc_date.set(String::new());
                on_toast.call("เพิ่มวันเปิดให้บริการเฉพาะกิจแล้ว".to_string());
                if let Some(st) = synced_state {
                    auto_sync_if_configured(st, on_toast);
                }
            }
            Err(e) => on_toast.call(e.to_string()),
        }
    };

    view! {
        <div class="card">
            <div class="controls-row" style="align-items: center;">
                <div>
                    <h2 class="card-title" style="margin: 0 0 2px;">"วันเปิดให้บริการเฉพาะกิจ"</h2>
                    <div class="muted">"วันเสาร์-อาทิตย์หรือวันหยุดที่คลินิกเปิดให้บริการเป็นกรณีพิเศษ (ระงับชั่วคราว กลับมาเปิดใช้ หรือลบทิ้งได้)"</div>
                </div>
                <div class="spacer"></div>
                {move || (!can_edit()).then(|| view! {
                    <button class="btn btn-soft btn-sm" on:click=move |_| on_open_admin.call(())>
                        "เข้าสู่ระบบ Admin / ผู้ช่วย เพื่อแก้ไข"
                    </button>
                })}
            </div>

            {move || can_edit().then(|| view! {
                <div class="adhoc-add-box">
                    <label class="calc-label" for="adhoc-open-date">"เลือกวันที่เปิดให้บริการเฉพาะกิจ"</label>
                    <div class="adhoc-add-row">
                        <input
                            id="adhoc-open-date"
                            type="date"
                            prop:value=new_adhoc_date
                            on:input=move |ev| set_new_adhoc_date.set(event_target_value(&ev))
                        />
                        <button type="button" class="btn btn-primary adhoc-add-btn" on:click=add_adhoc>
                            "+ เพิ่มวันเปิดเฉพาะกิจ"
                        </button>
                    </div>
                </div>
            })}

            <div class="table-wrap" style="margin-top: 12px;">
                <table>
                    <thead>
                        <tr>
                            <th>"วันที่"</th>
                            <th>"วันตามปฏิทินไทย"</th>
                            <th>"สถานะ"</th>
                            {move || can_edit().then(|| view! { <th style="text-align:right;">"จัดการ"</th> })}
                        </tr>
                    </thead>
                    <tbody>
                        {move || {
                            let list = adhoc_sorted();
                            if list.is_empty() {
                                let cols = if can_edit() { 4 } else { 3 };
                                view! {
                                    <tr>
                                        <td colspan=cols class="muted" style="text-align:center; padding: 14px;">
                                            "ยังไม่มีวันเปิดให้บริการเฉพาะกิจ"
                                        </td>
                                    </tr>
                                }.into_view()
                            } else {
                                list.into_iter().map(|(d, is_suspended)| {
                                    let d_toggle = d.clone();
                                    let d_del = d.clone();
                                    let thai_txt = NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                                        .map(format_thai_date)
                                        .unwrap_or_else(|_| d.clone());
                                    let thai_for_toggle = thai_txt.clone();
                                    let thai_for_del = thai_txt.clone();
                                    let row_cls = if is_suspended { "row-suspended" } else { "" };
                                    view! {
                                        <tr class=row_cls>
                                            <td class="date-main">{d.clone()}</td>
                                            <td>{thai_txt}</td>
                                            <td>
                                                {if is_suspended {
                                                    view! { <span class="badge badge-shift">"ระงับชั่วคราว"</span> }.into_view()
                                                } else {
                                                    view! { <span class="badge badge-ok">"เปิดให้บริการเฉพาะกิจ"</span> }.into_view()
                                                }}
                                            </td>
                                            {move || can_edit().then(|| {
                                                let dd_toggle = d_toggle.clone();
                                                let dd_del = d_del.clone();
                                                let tt_toggle = thai_for_toggle.clone();
                                                let tt_del = thai_for_del.clone();
                                                view! {
                                                    <td style="text-align:right; white-space: nowrap;">
                                                        <button
                                                            class="btn btn-sm"
                                                            style="margin-right: 6px;"
                                                            on:click=move |_| {
                                                                let target = dd_toggle.clone();
                                                                if is_suspended {
                                                                    // Re-enabling immediately
                                                                    touch_admin_session();
                                                                    let actor = auth_session.get().actor_label();
                                                                    let mut synced_state = None;
                                                                    set_state.update(|st| {
                                                                        if st.toggle_suspend_adhoc_open(&target, &actor, now_iso_bkk()).is_ok() {
                                                                            save_state(st);
                                                                            synced_state = Some(st.clone());
                                                                        }
                                                                    });
                                                                    on_toast.call("กลับมาเปิดใช้วันเปิดเฉพาะกิจแล้ว".to_string());
                                                                    if let Some(st) = synced_state {
                                                                        auto_sync_if_configured(st, on_toast);
                                                                    }
                                                                } else {
                                                                    let target_ok = target.clone();
                                                                    ask_confirm.call(ConfirmRequest {
                                                                        title: "ยืนยันการระงับวันเปิดเฉพาะกิจ".to_string(),
                                                                        message: format!(
                                                                            "ต้องการระงับวันเปิดให้บริการเฉพาะกิจ {} ({}) ชั่วคราวหรือไม่? รายการจะยังอยู่ในตารางและสามารถกดเปิดใช้ใหม่ได้ภายหลัง",
                                                                            tt_toggle, target
                                                                        ),
                                                                        confirm_label: "ยืนยันระงับ".to_string(),
                                                                        is_danger: true,
                                                                        on_confirm: Callback::new(move |_| {
                                                                            touch_admin_session();
                                                                            let actor = auth_session.get().actor_label();
                                                                            let mut synced_state = None;
                                                                            set_state.update(|st| {
                                                                                if st.toggle_suspend_adhoc_open(&target_ok, &actor, now_iso_bkk()).is_ok() {
                                                                                    save_state(st);
                                                                                    synced_state = Some(st.clone());
                                                                                }
                                                                            });
                                                                            on_toast.call("ระงับวันเปิดเฉพาะกิจชั่วคราวแล้ว".to_string());
                                                                            if let Some(st) = synced_state {
                                                                                auto_sync_if_configured(st, on_toast);
                                                                            }
                                                                        }),
                                                                    });
                                                                }
                                                            }
                                                        >{if is_suspended { "เปิดใช้" } else { "ระงับ" }}</button>
                                                        <button
                                                            class="btn btn-sm btn-danger"
                                                            on:click=move |_| {
                                                                let target_del = dd_del.clone();
                                                                let target_ok = dd_del.clone();
                                                                ask_confirm.call(ConfirmRequest {
                                                                    title: "ยืนยันการลบวันเปิดเฉพาะกิจ".to_string(),
                                                                    message: format!(
                                                                        "ต้องการลบวันเปิดให้บริการเฉพาะกิจ {} ({}) ออกจากรายการถาวรหรือไม่?",
                                                                        tt_del, target_del
                                                                    ),
                                                                    confirm_label: "ยืนยันลบ".to_string(),
                                                                    is_danger: true,
                                                                    on_confirm: Callback::new(move |_| {
                                                                        touch_admin_session();
                                                                        let actor = auth_session.get().actor_label();
                                                                        let mut synced_state = None;
                                                                        set_state.update(|st| {
                                                                            if st.remove_adhoc_open_by(&target_ok, &actor, now_iso_bkk()).is_ok() {
                                                                                save_state(st);
                                                                                synced_state = Some(st.clone());
                                                                            }
                                                                        });
                                                                        on_toast.call("ลบวันเปิดเฉพาะกิจแล้ว".to_string());
                                                                        if let Some(st) = synced_state {
                                                                            auto_sync_if_configured(st, on_toast);
                                                                        }
                                                                    }),
                                                                });
                                                            }
                                                        >"ลบ"</button>
                                                    </td>
                                                }
                                            })}
                                        </tr>
                                    }
                                }).collect_view()
                            }
                        }}
                    </tbody>
                </table>
            </div>
        </div>

        <div class="card">
            <div class="controls-row" style="align-items: center; margin-bottom: 10px;">
                <div>
                    <h2 class="card-title" style="margin: 0 0 2px;">"วันหยุดราชการประจำปี และวันหยุดพิเศษตามมติ ครม."</h2>
                    <div class="muted">
                        {move || {
                            let st = state.get();
                            match st.last_holiday_sync {
                                Some(ts) if !ts.is_empty() => format!(
                                    "อัปเดตวันหยุดอัตโนมัติล่าสุด: {} • สามารถระงับชั่วคราวและกลับมาเปิดใช้ได้ตลอดเวลา",
                                    format_sync_timestamp(&ts)
                                ),
                                _ => "ระบบอัปเดตวันหยุดราชการและมติ ครม. ล่วงหน้าอัตโนมัติทุกวันอาทิตย์ 01:00 น. (ระงับและเปิดใช้ใหม่ได้โดยรายการไม่หาย)".to_string(),
                            }
                        }}
                    </div>
                </div>
                <div class="spacer"></div>
                <select
                    on:change=move |ev| {
                        if let Ok(y) = event_target_value(&ev).parse::<i32>() {
                            set_selected_year.set(y);
                        }
                    }
                >
                    <option value="2026" selected=move || selected_year.get() == 2026>"พ.ศ. 2569 (2026)"</option>
                    <option value="2027" selected=move || selected_year.get() == 2027>"พ.ศ. 2570 (2027)"</option>
                    <option value="2028" selected=move || selected_year.get() == 2028>"พ.ศ. 2571 (2028)"</option>
                    <option value="2029" selected=move || selected_year.get() == 2029>"พ.ศ. 2572 (2029)"</option>
                    <option value="2030" selected=move || selected_year.get() == 2030>"พ.ศ. 2573 (2030)"</option>
                    <option value="2031" selected=move || selected_year.get() == 2031>"พ.ศ. 2574 (2031)"</option>
                </select>
            </div>

            {move || can_edit().then(|| view! {
                <div class="controls-row" style="margin-bottom: 14px; padding: 12px; border-radius: 12px; background: var(--surface-subtle);">
                    <div class="field">
                        <label>"วันที่หยุดเพิ่มเติม"</label>
                        <input
                            type="date"
                            prop:value=new_hol_date
                            on:input=move |ev| set_new_hol_date.set(event_target_value(&ev))
                        />
                    </div>
                    <div class="field" style="flex: 1;">
                        <label>"ชื่อวันหยุด (ไม่เกิน 80 ตัวอักษร)"</label>
                        <input
                            type="text"
                            maxlength="80"
                            placeholder="เช่น วันหยุดพิเศษโรงพยาบาล"
                            prop:value=new_hol_name
                            on:input=move |ev| set_new_hol_name.set(event_target_value(&ev))
                        />
                    </div>
                    <button class="btn btn-primary" on:click=add_holiday>"+ เพิ่มวันหยุด"</button>
                </div>
            })}

            <div class="table-wrap">
                <table>
                    <thead>
                        <tr>
                            <th>"วันที่"</th>
                            <th>"ชื่อวันหยุด"</th>
                            <th>"ประเภท / สถานะ"</th>
                            {move || can_edit().then(|| view! { <th style="text-align:right;">"จัดการ"</th> })}
                        </tr>
                    </thead>
                    <tbody>
                        <For
                            each=holidays
                            key=|h| format!("{}-{}-{}", h.date, h.name, h.is_suspended)
                            children=move |h| {
                                let d_toggle = h.date.clone();
                                let h_name_for_msg = h.name.clone();
                                let is_suspended = h.is_suspended;
                                let (kind, badge_cls) = if is_suspended {
                                    ("ระงับอยู่ (คลินิกเปิดตามปกติ)", "badge badge-shift")
                                } else if h.is_custom {
                                    ("กำหนดเอง", "badge badge-admin")
                                } else if h.is_synced {
                                    ("อัปเดตอัตโนมัติ (ครม./ราชการ)", "badge badge-ok")
                                } else if h.is_compensatory {
                                    ("วันชดเชย", "badge badge-shift")
                                } else {
                                    ("วันหยุดราชการ", "badge badge-shift")
                                };
                                let row_cls = if is_suspended { "row-suspended" } else { "" };
                                view! {
                                    <tr class=row_cls>
                                        <td class="date-main">{h.date.clone()}</td>
                                        <td>{h.name.clone()}</td>
                                        <td><span class=badge_cls>{kind}</span></td>
                                        {move || can_edit().then(|| {
                                            let dd = d_toggle.clone();
                                            let nm = h_name_for_msg.clone();
                                            view! {
                                                <td style="text-align:right; white-space: nowrap;">
                                                    <button
                                                        class=if is_suspended { "btn btn-sm btn-soft" } else { "btn btn-sm btn-danger" }
                                                        on:click=move |_| {
                                                            let target = dd.clone();
                                                            if is_suspended {
                                                                touch_admin_session();
                                                                let actor = auth_session.get().actor_label();
                                                                let mut synced_state = None;
                                                                set_state.update(|st| {
                                                                    if st.toggle_suspend_holiday(&target, &actor, now_iso_bkk()).is_ok() {
                                                                        save_state(st);
                                                                        synced_state = Some(st.clone());
                                                                    }
                                                                });
                                                                on_toast.call("กลับมาเปิดใช้วันหยุดแล้ว".to_string());
                                                                if let Some(st) = synced_state {
                                                                    auto_sync_if_configured(st, on_toast);
                                                                }
                                                            } else {
                                                                let target_ok = target.clone();
                                                                ask_confirm.call(ConfirmRequest {
                                                                    title: "ยืนยันการระงับวันหยุด".to_string(),
                                                                    message: format!(
                                                                        "ต้องการระงับวันหยุด \"{}\" ({}) หรือไม่? รายการจะยังคงแสดงอยู่ในตารางและสามารถกดเปิดใช้กลับคืนได้ตลอดเวลา",
                                                                        nm, target
                                                                    ),
                                                                    confirm_label: "ยืนยันระงับวันหยุด".to_string(),
                                                                    is_danger: true,
                                                                    on_confirm: Callback::new(move |_| {
                                                                        touch_admin_session();
                                                                        let actor = auth_session.get().actor_label();
                                                                        let mut synced_state = None;
                                                                        set_state.update(|st| {
                                                                            if st.toggle_suspend_holiday(&target_ok, &actor, now_iso_bkk()).is_ok() {
                                                                                save_state(st);
                                                                                synced_state = Some(st.clone());
                                                                            }
                                                                        });
                                                                        on_toast.call("ระงับวันหยุดเรียบร้อยแล้ว".to_string());
                                                                        if let Some(st) = synced_state {
                                                                            auto_sync_if_configured(st, on_toast);
                                                                        }
                                                                    }),
                                                                });
                                                            }
                                                        }
                                                    >{if is_suspended { "เปิดใช้" } else { "ระงับ" }}</button>
                                                </td>
                                            }
                                        })}
                                    </tr>
                                }
                            }
                        />
                    </tbody>
                </table>
            </div>
        </div>
    }
}
