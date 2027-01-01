use chrono::{Duration, NaiveDate};
use leptos::*;
use rjvax_core::{
    calculate_appointments, format_thai_date, is_closed_day, resolve_web_default_date,
    shift_months_clamped, ClinicState, IntervalGroup,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CalcUnit {
    Days,
    Weeks,
    Months,
    Years,
}

impl CalcUnit {
    fn label(self) -> &'static str {
        match self {
            Self::Days => "วัน",
            Self::Weeks => "สัปดาห์",
            Self::Months => "เดือน",
            Self::Years => "ปี",
        }
    }
}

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
pub fn ManualCalcView(state: ReadSignal<ClinicState>) -> impl IntoView {
    let (today_nd, now_hour) = current_local_date_and_hour();
    let (initial_date, _, _) = resolve_web_default_date(today_nd, now_hour, &state.get_untracked());

    let (base_date, set_base_date) = create_signal(initial_date);
    let (amount_text, set_amount_text) = create_signal("1".to_string());
    let (unit, set_unit) = create_signal(CalcUnit::Months);

    let parse_amount = move || -> i32 {
        amount_text
            .get()
            .trim()
            .parse::<i32>()
            .unwrap_or(0)
            .clamp(0, 3650)
    };

    let step_amount = move |delta: i32| {
        let next = (parse_amount() + delta).clamp(0, 3650);
        set_amount_text.set(next.to_string());
    };

    let at_min = move || parse_amount() <= 0;
    let at_max = move || parse_amount() >= 3650;

    let apply_preset = move |val: i32, u: CalcUnit| {
        set_amount_text.set(val.to_string());
        set_unit.set(u);
    };

    let clear_calc = move |_| {
        let (t, h) = current_local_date_and_hour();
        let (resolved, _, _) = resolve_web_default_date(t, h, &state.get());
        set_base_date.set(resolved);
        set_amount_text.set("0".to_string());
        set_unit.set(CalcUnit::Days);
    };

    let calc_result = move || {
        let st = state.get();
        let start = base_date.get();
        let raw_num = parse_amount();
        let u = unit.get();

        let raw_target = match u {
            CalcUnit::Days => start + Duration::days(raw_num as i64),
            CalcUnit::Weeks => start + Duration::days(raw_num as i64 * 7),
            CalcUnit::Months => shift_months_clamped(start, raw_num),
            CalcUnit::Years => shift_months_clamped(start, raw_num * 12),
        };

        // Always shift automatically off weekends & clinic holidays
        let mut final_target = raw_target;
        let mut shift_reason: Option<String> = None;
        let mut steps = 0;
        loop {
            let (closed, reason) = is_closed_day(final_target, &st);
            if !closed || steps > 30 {
                break;
            }
            if shift_reason.is_none() {
                shift_reason = reason;
            }
            final_target += Duration::days(1);
            steps += 1;
        }

        let shifted_days = (final_target - raw_target).num_days();
        let total_diff_days = (final_target - start).num_days();
        let (_, final_note) = is_closed_day(final_target, &st);
        let is_adhoc = final_note.as_deref() == Some("เปิดให้บริการเฉพาะกิจ");

        let status_text = if is_adhoc {
            "เปิดให้บริการเฉพาะกิจ".to_string()
        } else if shifted_days == 0 {
            "ตรงตามกำหนด (เปิดบริการ)".to_string()
        } else if let Some(r) = shift_reason {
            format!("เลื่อนจาก{} (+{} วัน)", r, shifted_days)
        } else {
            format!("เลื่อน +{} วัน", shifted_days)
        };

        let base_label = format_thai_date(start);
        let delta_label = format!("+ {} {}", raw_num, u.label());

        (
            base_label,
            delta_label,
            raw_target,
            final_target,
            shifted_days,
            total_diff_days,
            status_text,
        )
    };

    let standard_items = move || {
        let st = state.get();
        calculate_appointments(base_date.get(), &st, None)
    };

    view! {
        <div class="manual-calc-grid">
            <div class="card manual-calc-card">
                <div class="manual-calc-head">
                    <div>
                        <h2 class="card-title" style="margin-bottom: 2px;">"เครื่องคิดเลขคำนวณวันนัดด้วยตนเอง"</h2>
                        <p class="muted" style="margin: 0;">"คำนวณบวก วัน / สัปดาห์ / เดือน / ปี พร้อมเลื่อนวันหยุดคลินิกอัตโนมัติ"</p>
                    </div>
                    <button type="button" class="btn btn-sm" on:click=clear_calc>"ล้างค่า (C)"</button>
                </div>

                // Calculator Display Screen
                {move || {
                    let (base_label, delta_label, raw_target, final_target, shifted_days, total_diff_days, status_text) = calc_result();
                    let badge_cls = if shifted_days > 0 {
                        "badge badge-shift"
                    } else {
                        "badge badge-ok"
                    };
                    let diff_label = format!("ห่างจากวันตั้งต้น +{} วัน", total_diff_days);
                    view! {
                        <div class="calc-screen">
                            <div class="calc-expr">
                                <span class="calc-expr-base">{base_label}</span>
                                <span class="calc-expr-delta">{delta_label}</span>
                            </div>
                            <div class="calc-result-date">{format_thai_date(final_target)}</div>
                            <div class="calc-meta-row">
                                <span class=badge_cls>{status_text}</span>
                                <span class="calc-meta-chip">{diff_label}</span>
                                {(shifted_days != 0).then(|| view! {
                                    <span class="calc-meta-chip">
                                        {format!("วันเดิม: {}", format_thai_date(raw_target))}
                                    </span>
                                })}
                            </div>
                        </div>
                    }
                }}

                // Base Date Selector (date input + current working day only)
                <div class="calc-section">
                    <label class="calc-label" for="manual-base-date">"วันที่ตั้งต้น"</label>
                    <div class="calc-base-row">
                        <input
                            id="manual-base-date"
                            type="date"
                            prop:value=move || base_date.get().format("%Y-%m-%d").to_string()
                            on:input=move |ev| {
                                if let Ok(nd) = NaiveDate::parse_from_str(&event_target_value(&ev), "%Y-%m-%d") {
                                    set_base_date.set(nd);
                                }
                            }
                        />
                        <button
                            type="button"
                            class="btn btn-sm btn-soft"
                            on:click=move |_| {
                                let (t, h) = current_local_date_and_hour();
                                let (resolved, _, _) = resolve_web_default_date(t, h, &state.get());
                                set_base_date.set(resolved);
                            }
                        >
                            "วันทำการปัจจุบัน"
                        </button>
                    </div>
                </div>

                // Manual Amount Stepper (- | number | +) + Unit Row
                <div class="calc-section">
                    <label class="calc-label" for="manual-amount">"ระบุจำนวนและหน่วยเวลา"</label>
                    <div class="calc-input-row">
                        <div class="calc-stepper">
                            <button
                                type="button"
                                class="calc-step-btn"
                                aria-label="ลดจำนวน"
                                disabled=at_min
                                on:click=move |_| step_amount(-1)
                            >"−"</button>
                            <input
                                id="manual-amount"
                                type="number"
                                inputmode="numeric"
                                min="0"
                                max="3650"
                                class="calc-number-input"
                                prop:value=amount_text
                                on:input=move |ev| set_amount_text.set(event_target_value(&ev))
                            />
                            <button
                                type="button"
                                class="calc-step-btn"
                                aria-label="เพิ่มจำนวน"
                                disabled=at_max
                                on:click=move |_| step_amount(1)
                            >"+"</button>
                        </div>

                        <div class="calc-unit-group">
                            <button
                                type="button"
                                class=move || if unit.get() == CalcUnit::Days { "calc-pill active" } else { "calc-pill" }
                                on:click=move |_| set_unit.set(CalcUnit::Days)
                            >"วัน"</button>
                            <button
                                type="button"
                                class=move || if unit.get() == CalcUnit::Weeks { "calc-pill active" } else { "calc-pill" }
                                on:click=move |_| set_unit.set(CalcUnit::Weeks)
                            >"สัปดาห์"</button>
                            <button
                                type="button"
                                class=move || if unit.get() == CalcUnit::Months { "calc-pill active" } else { "calc-pill" }
                                on:click=move |_| set_unit.set(CalcUnit::Months)
                            >"เดือน"</button>
                            <button
                                type="button"
                                class=move || if unit.get() == CalcUnit::Years { "calc-pill active" } else { "calc-pill" }
                                on:click=move |_| set_unit.set(CalcUnit::Years)
                            >"ปี"</button>
                        </div>
                    </div>
                </div>

                // Quick Calculator Keypad
                <div class="calc-section" style="margin-bottom: 0;">
                    <span class="calc-label">"ปุ่มกดลัด (กดเพื่อคำนวณทันที)"</span>
                    <div class="calc-keypad">
                        <button type="button" class="calc-key" on:click=move |_| apply_preset(3, CalcUnit::Days)>"+3 วัน"</button>
                        <button type="button" class="calc-key" on:click=move |_| apply_preset(7, CalcUnit::Days)>"+7 วัน"</button>
                        <button type="button" class="calc-key" on:click=move |_| apply_preset(10, CalcUnit::Days)>"+10 วัน"</button>
                        <button type="button" class="calc-key" on:click=move |_| apply_preset(14, CalcUnit::Days)>"+14 วัน"</button>
                        <button type="button" class="calc-key" on:click=move |_| apply_preset(28, CalcUnit::Days)>"+28 วัน"</button>
                        <button type="button" class="calc-key" on:click=move |_| apply_preset(45, CalcUnit::Days)>"+45 วัน"</button>
                        <button type="button" class="calc-key calc-key-month" on:click=move |_| apply_preset(1, CalcUnit::Months)>"+1 เดือน"</button>
                        <button type="button" class="calc-key calc-key-month" on:click=move |_| apply_preset(2, CalcUnit::Months)>"+2 เดือน"</button>
                        <button type="button" class="calc-key calc-key-month" on:click=move |_| apply_preset(3, CalcUnit::Months)>"+3 เดือน"</button>
                        <button type="button" class="calc-key calc-key-month" on:click=move |_| apply_preset(6, CalcUnit::Months)>"+6 เดือน"</button>
                        <button type="button" class="calc-key calc-key-month" on:click=move |_| apply_preset(7, CalcUnit::Months)>"+7 เดือน"</button>
                        <button type="button" class="calc-key calc-key-month" on:click=move |_| apply_preset(1, CalcUnit::Years)>"+1 ปี"</button>
                    </div>
                </div>
            </div>

            // Compact 9-Interval Summary for the chosen Base Date (Right column on Desktop)
            <div class="card manual-ref-card">
                <h3 class="card-title">
                    {move || format!("ตารางนัดมาตรฐาน 9 ช่วง สำหรับวันตั้งต้น {}", format_thai_date(base_date.get()))}
                </h3>
                <div class="day-rows">
                    {move || standard_items().into_iter().map(|item| {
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
                        view! {
                            <div class=row_cls>
                                <span class="vax-label">{item.label}</span>
                                <div class="manual-ref-right">
                                    <span class=date_cls>{item.thai_display}</span>
                                    <span class="muted">{item.note}</span>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            </div>
        </div>
    }
}
