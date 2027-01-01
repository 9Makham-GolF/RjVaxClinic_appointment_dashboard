use crate::storage::trigger_print;
use chrono::{Duration, NaiveDate};
use leptos::*;
use rjvax_core::{
    calculate_appointments, format_thai_date, is_closed_day, monday_of_week,
    resolve_web_default_date, AppointmentItem, ClinicState, IntervalGroup,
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
struct DayCardData {
    date: NaiveDate,
    thai_header: String,
    closed: bool,
    closed_reason: Option<String>,
    items: Vec<AppointmentItem>,
}

#[component]
pub fn CalculatorView(
    state: ReadSignal<ClinicState>,
    #[allow(unused_variables)] on_toast: Callback<String>,
) -> impl IntoView {
    let (today_nd, now_hour) = current_local_date_and_hour();
    let (initial_date, _auto_next_week, initial_notice) =
        resolve_web_default_date(today_nd, now_hour, &state.get_untracked());

    let (selected_date, set_selected_date) = create_signal(initial_date);
    let (auto_notice, set_auto_notice) = create_signal(initial_notice);
    let (week_note, set_week_note) = create_signal(String::new());

    let week_monday = move || monday_of_week(selected_date.get());
    let week_friday = move || week_monday() + Duration::days(4);

    let week_cards = move || -> Vec<DayCardData> {
        let st = state.get();
        let mon = week_monday();
        (0..5)
            .map(|i| {
                let d = mon + Duration::days(i);
                let (closed, reason) = is_closed_day(d, &st);
                let items = if closed {
                    vec![]
                } else {
                    calculate_appointments(d, &st, None)
                };
                DayCardData {
                    date: d,
                    thai_header: format_thai_date(d),
                    closed,
                    closed_reason: reason,
                    items,
                }
            })
            .collect()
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

    view! {
        {move || auto_notice.get().map(|msg| view! {
            <div class="notice-banner">{msg}</div>
        })}

        // Compact Top Strip: Week Title + Print A4 Button
        <div class="weekly-header-bar no-print">
            <div>
                <h2 class="weekly-heading">
                    {move || format!(
                        "ตารางวันนัดหมายประจำสัปดาห์ {} – {}",
                        format_thai_date(week_monday()),
                        format_thai_date(week_friday())
                    )}
                </h2>
                <div class="legend-row">
                    <span class="legend-chip legend-month">"กลุ่มนัดรายเดือน (1, 2, 3, 6 เดือน)"</span>
                    <span class="legend-chip legend-followup">"กลุ่มติดตามอาการ (ติดตามครั้ง 1–2)"</span>
                    <span class="legend-chip legend-extra">"เพิ่มเติม (7 วัน, 7 เดือน, 1 ปี)"</span>
                </div>
            </div>
            <button class="btn btn-primary" on:click=move |_| trigger_print()>
                "พิมพ์กระดาษ A4 (จ.–ศ.)"
            </button>
        </div>

        // Print-Only Header for A4 Portrait
        <div class="print-only-header">
            <img class="print-logo" src="logo-clinic.svg" alt="" />
            <div>
                <h1>"ตารางวันนัดหมายรายสัปดาห์ — คลินิกวัคซีนผู้ใหญ่ครบวงจร โรงพยาบาลราชวิถี"</h1>
                <p>
                    {move || format!(
                        "ประจำสัปดาห์ {} ถึง {}",
                        format_thai_date(week_monday()),
                        format_thai_date(week_friday())
                    )}
                </p>
            </div>
        </div>

        // v2-Style 2x3 Weekly Grid (5 Working Days Mon-Fri + 6th Note Box bottom-right)
        <div class="weekly-grid-2x3">
            {move || week_cards().into_iter().map(|day| {
                let is_today = day.date == today_nd;
                let card_cls = if day.closed {
                    "day-card day-card-closed"
                } else if is_today {
                    "day-card day-card-today"
                } else {
                    "day-card"
                };

                view! {
                    <section class=card_cls>
                        <header class="day-card-header">
                            <span class="day-card-title">{day.thai_header}</span>
                            {if day.closed {
                                view! { <span class="day-status-closed">"ปิดทำการ"</span> }.into_view()
                            } else if is_today {
                                view! { <span class="day-status-today">"วันนี้"</span> }.into_view()
                            } else {
                                view! { <span class="day-status-open">"เปิดบริการ"</span> }.into_view()
                            }}
                        </header>

                        {if day.closed {
                            view! {
                                <div class="day-closed-body">
                                    <div class="day-closed-label">"คลินิกปิดทำการ"</div>
                                    <div class="day-closed-reason">
                                        {day.closed_reason.unwrap_or_else(|| "วันหยุดราชการ".to_string())}
                                    </div>
                                </div>
                            }.into_view()
                        } else {
                            view! {
                                <div class="day-rows">
                                    {day.items.into_iter().map(|item| {
                                        let row_cls = match item.group {
                                            IntervalGroup::Primary => "vax-row vax-row-month",
                                            IntervalGroup::FollowUp => "vax-row vax-row-followup",
                                            IntervalGroup::Occasional => "vax-row vax-row-extra",
                                        };
                                        let date_cls = if item.shifted_days > 0 {
                                            "vax-date vax-date-shifted"
                                        } else {
                                            "vax-date"
                                        };
                                        let shift_tag = if item.shifted_days > 0 {
                                            format!(" (+{})", item.shifted_days)
                                        } else {
                                            String::new()
                                        };
                                        view! {
                                            <div class=row_cls>
                                                <span class="vax-label">{item.label}</span>
                                                <span class=date_cls>
                                                    {item.thai_short}
                                                    {(!shift_tag.is_empty()).then(|| view! {
                                                        <span class="vax-shift">{shift_tag}</span>
                                                    })}
                                                </span>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_view()
                        }}
                    </section>
                }
            }).collect_view()}

            // 6th Card (Bottom-Right): Weekly Note Box (editable on screen + ruled lines on A4 print)
            <section class="day-card note-card">
                <header class="day-card-header note-card-header">
                    <span class="day-card-title">"บันทึกเพิ่มเติม (Note)"</span>
                    <span class="note-subtitle no-print">"พิมพ์ลงกระดาษ A4 ได้"</span>
                </header>
                <div class="note-body">
                    <textarea
                        class="note-textarea no-print"
                        placeholder="พิมพ์โน้ตประจำสัปดาห์ไว้ก่อนสั่งพิมพ์ หรือเว้นว่างไว้จดด้วยปากกาบนกระดาษ A4..."
                        prop:value=week_note
                        on:input=move |ev| set_week_note.set(event_target_value(&ev))
                    ></textarea>
                    <div class="note-print-area">
                        {move || {
                            let txt = week_note.get();
                            if txt.trim().is_empty() {
                                view! {
                                    <div class="note-lines">
                                        <div class="note-line"></div>
                                        <div class="note-line"></div>
                                        <div class="note-line"></div>
                                        <div class="note-line"></div>
                                        <div class="note-line"></div>
                                        <div class="note-line"></div>
                                        <div class="note-line"></div>
                                        <div class="note-line"></div>
                                    </div>
                                }.into_view()
                            } else {
                                view! { <div class="note-print-text">{txt}</div> }.into_view()
                            }
                        }}
                    </div>
                </div>
            </section>
        </div>

        // Week Selector Bar moved BELOW the 2x3 Weekly Grid
        <div class="card week-footer-controls no-print">
            <div class="week-nav-bar" style="margin-bottom: 0; justify-content: center;">
                <button class="btn" on:click=move |_| shift_week(-1)>"◀ สัปดาห์ก่อนหน้า"</button>
                <button class="btn btn-soft" on:click=reset_current_week>"สัปดาห์ปัจจุบัน"</button>
                <button class="btn" on:click=move |_| shift_week(1)>"สัปดาห์ถัดไป ▶"</button>
                <div class="week-jump-inline">
                    <label for="jump-date" class="muted">"ไปที่วันที่:"</label>
                    <input
                        id="jump-date"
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
            </div>
        </div>
    }
}
