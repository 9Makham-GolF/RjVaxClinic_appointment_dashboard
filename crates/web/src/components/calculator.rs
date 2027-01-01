use crate::storage::{copy_text, trigger_print};
use chrono::{Duration, NaiveDate};
use leptos::*;
use rjvax_core::{
    calculate_appointments, format_thai_date, is_closed_day, monday_of_week,
    resolve_web_default_date, AppointmentItem, BalanceMode, ClinicState, INTERVAL_SPECS,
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

#[derive(Clone)]
struct DayColumn {
    date: NaiveDate,
    thai_header: String,
    closed: bool,
    closed_reason: Option<String>,
    items: Vec<AppointmentItem>,
}

#[component]
pub fn CalculatorView(
    state: ReadSignal<ClinicState>,
    on_toast: Callback<String>,
) -> impl IntoView {
    let (today_nd, now_hour) = current_local_date_and_hour();
    let (initial_date, _auto_next_week, initial_notice) =
        resolve_web_default_date(today_nd, now_hour, &state.get_untracked());

    let (selected_date, set_selected_date) = create_signal(initial_date);
    let (mode_override, set_mode_override) = create_signal(String::new());
    let (auto_notice, set_auto_notice) = create_signal(initial_notice);

    let active_mode = move || match mode_override.get().as_str() {
        "max_2" => Some(BalanceMode::Max2),
        "max_1" => Some(BalanceMode::Max1),
        "none" => Some(BalanceMode::None),
        _ => None,
    };

    let week_monday = move || monday_of_week(selected_date.get());
    let week_friday = move || week_monday() + Duration::days(4);

    let week_columns = move || -> Vec<DayColumn> {
        let st = state.get();
        let mon = week_monday();
        let ov = active_mode();
        (0..5)
            .map(|i| {
                let d = mon + Duration::days(i);
                let (closed, reason) = is_closed_day(d, &st);
                let items = if closed {
                    vec![]
                } else {
                    calculate_appointments(d, &st, ov)
                };
                DayColumn {
                    date: d,
                    thai_header: format_thai_date(d),
                    closed,
                    closed_reason: reason,
                    items,
                }
            })
            .collect()
    };

    let daily_items = move || {
        let st = state.get();
        calculate_appointments(selected_date.get(), &st, active_mode())
    };

    let shift_week = move |delta_weeks: i64| {
        let next_mon = week_monday() + Duration::days(delta_weeks * 7);
        set_selected_date.set(next_mon);
        set_auto_notice.set(None);
    };

    let reset_current_week = move |_| {
        let (t, h) = current_local_date_and_hour();
        let (resolved, _, notice) = resolve_web_default_date(t, h, &state.get());
        set_selected_date.set(resolved);
        set_auto_notice.set(notice);
    };

    let copy_selected_day = move |_| {
        let d = selected_date.get();
        let lines: Vec<String> = daily_items()
            .into_iter()
            .map(|i| format!("{}: {} ({})", i.label, i.thai_display, i.note))
            .collect();
        let text = format!(
            "ตารางวันนัดหมาย RJ.VaxClinic ({})
{}",
            format_thai_date(d),
            lines.join("
")
        );
        copy_text(&text);
        on_toast.call("คัดลอกตารางวันนัดของวันที่เลือกแล้ว".to_string());
    };

    let print_a4 = move |_| {
        trigger_print();
    };

    view! {
        {move || auto_notice.get().map(|msg| view! {
            <div class="notice-banner">{msg}</div>
        })}

        // Controls + Week Selector + A4 Print Button
        <div class="card controls-card">
            <div class="week-nav-bar">
                <button class="btn" on:click=move |_| shift_week(-1)>"◀ สัปดาห์ก่อนหน้า"</button>
                <span class="week-range-pill">
                    {move || format!(
                        "สัปดาห์ {} – {}",
                        format_thai_date(week_monday()),
                        format_thai_date(week_friday())
                    )}
                </span>
                <button class="btn" on:click=reset_current_week>"สัปดาห์ปัจจุบัน"</button>
                <button class="btn" on:click=move |_| shift_week(1)>"สัปดาห์ถัดไป ▶"</button>
                <div class="spacer"></div>
                <button class="btn btn-primary" on:click=print_a4>
                    "พิมพ์กระดาษ A4 (จ.–ศ.)"
                </button>
            </div>

            <div class="controls-row">
                <div class="field">
                    <label>"เลือกวันที่ (หรือคลิกหัวตาราง จ.–ศ.)"</label>
                    <input
                        type="date"
                        prop:value=move || selected_date.get().format("%Y-%m-%d").to_string()
                        on:input=move |ev| {
                            if let Ok(nd) = NaiveDate::parse_from_str(&event_target_value(&ev), "%Y-%m-%d") {
                                set_selected_date.set(nd);
                                set_auto_notice.set(None);
                            }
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
                <div class="spacer"></div>
                <button class="btn btn-soft" on:click=copy_selected_day>
                    {move || format!("คัดลอกวันที่เลือก ({})", format_thai_date(selected_date.get()))}
                </button>
            </div>
        </div>

        // Weekly 5-Day Matrix Board (Shown on Screen AND Formatted Perfectly for A4 Portrait Print)
        <div class="card">
            <div class="print-only-header">
                <h1>"ตารางวันนัดหมายรายสัปดาห์ — คลินิกวัคซีนผู้ใหญ่ครบวงจร โรงพยาบาลราชวิถี"</h1>
                <p>
                    {move || format!(
                        "ประจำสัปดาห์ {} ถึง {}",
                        format_thai_date(week_monday()),
                        format_thai_date(week_friday())
                    )}
                </p>
            </div>

            <div class="controls-row no-print" style="margin-bottom: 10px; align-items: center;">
                <h2 class="card-title" style="margin: 0;">"ตารางรายสัปดาห์ (จันทร์ – ศุกร์)"</h2>
                <span class="muted">"คลิกที่ช่องวันที่เพื่อคัดลอกได้ทันที หรือคลิกหัวคอลัมน์เพื่อดูรายละเอียดรายวันด้านล่าง"</span>
            </div>

            <div class="table-wrap">
                <table class="weekly-table">
                    <thead>
                        <tr>
                            <th class="interval-col">"ช่วงนัด"</th>
                            {move || week_columns().into_iter().map(|col| {
                                let d = col.date;
                                let is_sel = selected_date.get() == d;
                                let cls = if col.closed {
                                    "day-col-header day-col-closed"
                                } else if is_sel {
                                    "day-col-header day-col-active"
                                } else {
                                    "day-col-header"
                                };
                                view! {
                                    <th
                                        class=cls
                                        style="cursor: pointer;"
                                        on:click=move |_| set_selected_date.set(d)
                                    >
                                        <div>{col.thai_header}</div>
                                        {col.closed.then(|| view! {
                                            <div style="font-size: 11px; font-weight: 600;">
                                                {col.closed_reason.unwrap_or_else(|| "ปิดทำการ".to_string())}
                                            </div>
                                        })}
                                    </th>
                                }
                            }).collect_view()}
                        </tr>
                    </thead>
                    <tbody>
                        {move || {
                            let cols = week_columns();
                            INTERVAL_SPECS.iter().enumerate().map(|(row_idx, spec)| {
                                // Subtle top border before "ติดตามครั้ง 1" (idx 4) and "7 วัน" (idx 6)
                                let tr_cls = if row_idx == 4 || row_idx == 6 { "row-divider-top" } else { "" };
                                view! {
                                    <tr class=tr_cls>
                                        <td><strong>{spec.label}</strong></td>
                                        {cols.iter().map(|col| {
                                            if col.closed {
                                                view! {
                                                    <td class="day-cell-closed">"—"</td>
                                                }.into_view()
                                            } else if let Some(item) = col.items.get(row_idx) {
                                                let copy_str = format!("{} ({}): {}", item.label, col.thai_header, item.thai_display);
                                                let date_cls = if item.shifted_days > 0 { "cell-date-shifted" } else { "cell-date" };
                                                let shift_txt = if item.shifted_days > 0 {
                                                    format!("+{} วัน", item.shifted_days)
                                                } else {
                                                    String::new()
                                                };
                                                let short_d = item.thai_short.clone();
                                                view! {
                                                    <td
                                                        class="day-cell"
                                                        title="คลิกเพื่อคัดลอก"
                                                        on:click=move |_| {
                                                            copy_text(&copy_str);
                                                            on_toast.call("คัดลอกวันนัดแล้ว".to_string());
                                                        }
                                                    >
                                                        <div class=date_cls>{short_d}</div>
                                                        {(!shift_txt.is_empty()).then(|| view! {
                                                            <div class="cell-sub">{shift_txt}</div>
                                                        })}
                                                    </td>
                                                }.into_view()
                                            } else {
                                                view! { <td class="day-cell">"-"</td> }.into_view()
                                            }
                                        }).collect_view()}
                                    </tr>
                                }
                            }).collect_view()
                        }}
                    </tbody>
                </table>
            </div>
        </div>

        // Detailed Single-Day Breakdown (Hidden during A4 Print)
        <div class="card daily-detail-card no-print">
            <div class="controls-row" style="margin-bottom: 10px; align-items: center;">
                <h2 class="card-title" style="margin: 0;">
                    {move || format!("รายละเอียดรายวัน: {}", format_thai_date(selected_date.get()))}
                </h2>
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
                            each=daily_items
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
                    </tbody>
                </table>
            </div>
        </div>
    }
}
