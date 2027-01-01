use crate::storage::copy_text;
use chrono::{{Datelike, NaiveDate}};
use leptos::*;
use rjvax_core::{
    calculate_appointments, resolve_web_default_date, BalanceMode, ClinicState, IntervalGroup,
};

fn current_local_date_and_hour() -> (NaiveDate, u32) {
    let d = js_sys::Date::new_0();
    let y = d.get_full_year() as i32;
    let m = d.get_month() + 1;
    let day = d.get_date();
    let hour = d.get_hours();
    let nd = NaiveDate::from_ymd_opt(y, m, day)
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
    (nd, hour)
}

#[component]
pub fn CalculatorView(
    state: ReadSignal<ClinicState>,
    on_toast: Callback<String>,
) -> impl IntoView {
    let (today_nd, now_hour) = current_local_date_and_hour();
    let (initial_date, _auto_next_week, initial_notice) =
        resolve_web_default_date(today_nd, now_hour, &state.get_untracked());

    let default_iso = initial_date.format("%Y-%m-%d").to_string();
    let (start_date_str, set_start_date_str) = create_signal(default_iso);
    let (group_filter, set_group_filter) = create_signal("all".to_string());
    let (mode_override, set_mode_override) = create_signal("".to_string());
    let (auto_notice, set_auto_notice) = create_signal(initial_notice);

    let parsed_date = move || {
        NaiveDate::parse_from_str(&start_date_str.get(), "%Y-%m-%d").unwrap_or(initial_date)
    };

    let all_items = move || {
        let st = state.get();
        let ov = match mode_override.get().as_str() {
            "max_2" => Some(BalanceMode::Max2),
            "max_1" => Some(BalanceMode::Max1),
            "none" => Some(BalanceMode::None),
            _ => None,
        };
        calculate_appointments(parsed_date(), &st, ov)
    };

    let primary_items = move || {
        let filter = group_filter.get();
        all_items()
            .into_iter()
            .filter(|i| match filter.as_str() {
                "short" => i.group == IntervalGroup::ShortTerm,
                "long" => i.group == IntervalGroup::LongTerm,
                "occasional" => false,
                _ => i.group != IntervalGroup::Occasional,
            })
            .collect::<Vec<_>>()
    };

    let occasional_items = move || {
        let filter = group_filter.get();
        if filter == "short" || filter == "long" {
            return vec![];
        }
        all_items()
            .into_iter()
            .filter(|i| i.group == IntervalGroup::Occasional)
            .collect::<Vec<_>>()
    };

    let copy_all = move |_| {
        let lines: Vec<String> = all_items()
            .into_iter()
            .map(|i| format!("{}: {} ({})", i.label, i.thai_display, i.note))
            .collect();
        let text = format!(
            "ตารางวันนัดหมาย RJ.VaxClinic (เริ่มนับ {})
{}",
            start_date_str.get(),
            lines.join("
")
        );
        copy_text(&text);
        on_toast.call("คัดลอกตารางนัดหมายทั้งหมดแล้ว".to_string());
    };

    let reset_default = move |_| {
        let (t, h) = current_local_date_and_hour();
        let (resolved, _, notice) = resolve_web_default_date(t, h, &state.get());
        set_start_date_str.set(resolved.format("%Y-%m-%d").to_string());
        set_auto_notice.set(notice);
    };

    view! {
        {move || auto_notice.get().map(|msg| view! {
            <div class="notice-banner">{msg}</div>
        })}

        <div class="card">
            <div class="controls-row">
                <div class="field">
                    <label>"วันที่เริ่มรับบริการ"</label>
                    <input
                        type="date"
                        prop:value=start_date_str
                        on:input=move |ev| {
                            set_start_date_str.set(event_target_value(&ev));
                            set_auto_notice.set(None);
                        }
                    />
                </div>
                <div class="field">
                    <label>"โหมดเกลี่ยวันนัด"</label>
                    <select
                        prop:value=mode_override
                        on:change=move |ev| set_mode_override.set(event_target_value(&ev))
                    >
                        <option value="">"ตามค่าเริ่มต้นของคลินิก"</option>
                        <option value="max_2">"เกลี่ยสมดุล (ไม่เกิน 2 วันซ้ำ)"</option>
                        <option value="max_1">"เข้มงวด (ไม่ซ้ำวันในสัปดาห์)"</option>
                        <option value="none">"ไม่เกลี่ย (เลื่อนเฉพาะวันหยุด)"</option>
                    </select>
                </div>
                <button class="btn" on:click=reset_default>
                    "วันทำการปัจจุบัน"
                </button>
                <div class="spacer"></div>
                <button class="btn btn-primary" on:click=copy_all>
                    "คัดลอกทั้งหมด"
                </button>
            </div>
        </div>

        <div class="card">
            <div class="controls-row" style="margin-bottom: 12px; align-items: center;">
                <h2 class="card-title" style="margin: 0;">"ตารางวันนัดหมาย"</h2>
                <div class="spacer"></div>
                <div class="filter-pills">
                    <button
                        class=move || if group_filter.get() == "all" { "btn btn-sm btn-soft" } else { "btn btn-sm" }
                        on:click=move |_| set_group_filter.set("all".to_string())
                    >"ทั้งหมด (9)"</button>
                    <button
                        class=move || if group_filter.get() == "short" { "btn btn-sm btn-soft" } else { "btn btn-sm" }
                        on:click=move |_| set_group_filter.set("short".to_string())
                    >"ระยะสั้น (2)"</button>
                    <button
                        class=move || if group_filter.get() == "long" { "btn btn-sm btn-soft" } else { "btn btn-sm" }
                        on:click=move |_| set_group_filter.set("long".to_string())
                    >"ระยะยาว (5)"</button>
                    <button
                        class=move || if group_filter.get() == "occasional" { "btn btn-sm btn-soft" } else { "btn btn-sm" }
                        on:click=move |_| set_group_filter.set("occasional".to_string())
                    >"7 วัน / 7 เดือน (2)"</button>
                </div>
            </div>

            <div class="table-wrap">
                <table>
                    <thead>
                        <tr>
                            <th>"ช่วงระยะนัด"</th>
                            <th>"วันนัดหมาย"</th>
                            <th>"สถานะ"</th>
                            <th style="text-align: right;">"จัดการ"</th>
                        </tr>
                    </thead>
                    <tbody>
                        <For
                            each=primary_items
                            key=|item| format!("{}-{}", item.id, item.target_date)
                            children=move |item| {
                                let badge_cls = if item.shifted_days == 0 {
                                    "badge badge-ok"
                                } else {
                                    "badge badge-shift"
                                };
                                let copy_line = format!("{}: {}", item.label, item.thai_display);
                                view! {
                                    <tr>
                                        <td><strong>{item.label.clone()}</strong></td>
                                        <td>
                                            <div class="date-main">{item.thai_display.clone()}</div>
                                            <div class="date-iso">"เดิม " {item.base_date.clone()}</div>
                                        </td>
                                        <td><span class=badge_cls>{item.note.clone()}</span></td>
                                        <td style="text-align: right;">
                                            <button
                                                class="btn btn-sm"
                                                on:click=move |_| {
                                                    copy_text(&copy_line);
                                                    on_toast.call("คัดลอกวันนัดแล้ว".to_string());
                                                }
                                            >"คัดลอก"</button>
                                        </td>
                                    </tr>
                                }
                            }
                        />

                        {move || (!occasional_items().is_empty()).then(|| view! {
                            <tr class="section-divider-row">
                                <td colspan="4">"ช่วงระยะเพิ่มเติม (ใช้งานน้อยกว่า — 7 วัน และ 7 เดือน)"</td>
                            </tr>
                        })}

                        <For
                            each=occasional_items
                            key=|item| format!("{}-{}", item.id, item.target_date)
                            children=move |item| {
                                let badge_cls = if item.shifted_days == 0 {
                                    "badge badge-ok"
                                } else {
                                    "badge badge-shift"
                                };
                                let copy_line = format!("{}: {}", item.label, item.thai_display);
                                view! {
                                    <tr class="row-occasional">
                                        <td>
                                            <strong>{item.label.clone()}</strong>
                                            <span class="badge badge-extra">"เพิ่มเติม"</span>
                                        </td>
                                        <td>
                                            <div class="date-main">{item.thai_display.clone()}</div>
                                            <div class="date-iso">"เดิม " {item.base_date.clone()}</div>
                                        </td>
                                        <td><span class=badge_cls>{item.note.clone()}</span></td>
                                        <td style="text-align: right;">
                                            <button
                                                class="btn btn-sm"
                                                on:click=move |_| {
                                                    copy_text(&copy_line);
                                                    on_toast.call("คัดลอกวันนัดแล้ว".to_string());
                                                }
                                            >"คัดลอก"</button>
                                        </td>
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
