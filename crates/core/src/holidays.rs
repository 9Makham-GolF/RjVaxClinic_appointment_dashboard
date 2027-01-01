use crate::state::ClinicState;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HolidayEntry {
    pub date: String,
    pub name: String,
    pub is_custom: bool,
    pub is_compensatory: bool,
    #[serde(default)]
    pub is_synced: bool,
    #[serde(default)]
    pub is_suspended: bool,
}

const FIXED_HOLIDAYS: &[(u32, u32, &str)] = &[
    (1, 1, "วันขึ้นปีใหม่"),
    (4, 6, "วันจักรี"),
    (4, 13, "วันสงกรานต์"),
    (4, 14, "วันสงกรานต์"),
    (4, 15, "วันสงกรานต์"),
    (5, 1, "วันแรงงานแห่งชาติ"),
    (5, 4, "วันฉัตรมงคล"),
    (6, 3, "วันเฉลิมพระชนมพรรษาสมเด็จพระนางเจ้าฯ"),
    (7, 28, "วันเฉลิมพระชนมพรรษาพระบาทสมเด็จพระเจ้าอยู่หัว"),
    (8, 12, "วันแม่แห่งชาติ"),
    (10, 13, "วันนวมินทรมหาราช"),
    (10, 23, "วันปิยมหาราช"),
    (12, 5, "วันพ่อแห่งชาติ"),
    (12, 10, "วันรัฐธรรมนูญ"),
    (12, 31, "วันสิ้นปี"),
];

fn movable_lunar_holidays(year: i32) -> Vec<(u32, u32, &'static str)> {
    match year {
        2026 => vec![
            (3, 3, "วันมาฆบูชา"),
            (5, 31, "วันวิสาขบูชา"),
            (7, 29, "วันอาสาฬหบูชา"),
            (7, 30, "วันเข้าพรรษา"),
        ],
        2027 => vec![
            (2, 21, "วันมาฆบูชา"),
            (5, 20, "วันวิสาขบูชา"),
            (7, 18, "วันอาสาฬหบูชา"),
            (7, 19, "วันเข้าพรรษา"),
        ],
        2028 => vec![
            (2, 9, "วันมาฆบูชา"),
            (5, 8, "วันวิสาขบูชา"),
            (7, 6, "วันอาสาฬหบูชา"),
            (7, 7, "วันเข้าพรรษา"),
        ],
        2029 => vec![
            (2, 28, "วันมาฆบูชา"),
            (5, 27, "วันวิสาขบูชา"),
            (7, 25, "วันอาสาฬหบูชา"),
            (7, 26, "วันเข้าพรรษา"),
        ],
        2030 => vec![
            (2, 17, "วันมาฆบูชา"),
            (5, 16, "วันวิสาขบูชา"),
            (7, 14, "วันอาสาฬหบูชา"),
            (7, 15, "วันเข้าพรรษา"),
        ],
        _ => vec![],
    }
}

pub fn is_weekend(date: NaiveDate) -> bool {
    matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
}

pub fn monday_of_week(date: NaiveDate) -> NaiveDate {
    let offset = date.weekday().num_days_from_monday() as i64;
    date - Duration::days(offset)
}

/// Builds all holidays for a year including suspended ones (marked with `is_suspended = true`).
pub fn build_all_year_holidays(year: i32, state: &ClinicState) -> BTreeMap<String, HolidayEntry> {
    let mut map: BTreeMap<String, HolidayEntry> = BTreeMap::new();
    let year_prefix = format!("{year}-");

    let mut base_list: Vec<(NaiveDate, String)> = Vec::new();
    for &(m, d, name) in FIXED_HOLIDAYS {
        if let Some(dt) = NaiveDate::from_ymd_opt(year, m, d) {
            base_list.push((dt, name.to_string()));
        }
    }
    for (m, d, name) in movable_lunar_holidays(year) {
        if let Some(dt) = NaiveDate::from_ymd_opt(year, m, d) {
            base_list.push((dt, name.to_string()));
        }
    }

    for (dt, name) in &base_list {
        let key = dt.format("%Y-%m-%d").to_string();
        map.insert(
            key.clone(),
            HolidayEntry {
                date: key,
                name: name.clone(),
                is_custom: false,
                is_compensatory: false,
                is_synced: false,
                is_suspended: false,
            },
        );
    }

    for (dt, name) in &base_list {
        if is_weekend(*dt) {
            let mut next = *dt + Duration::days(1);
            while is_weekend(next) || map.contains_key(&next.format("%Y-%m-%d").to_string()) {
                next += Duration::days(1);
            }
            if next.year() == year {
                let comp_key = next.format("%Y-%m-%d").to_string();
                map.insert(
                    comp_key.clone(),
                    HolidayEntry {
                        date: comp_key,
                        name: format!("ชดเชย{}", name),
                        is_custom: false,
                        is_compensatory: true,
                        is_synced: false,
                        is_suspended: false,
                    },
                );
            }
        }
    }

    // Merge auto-synced Thai government / special / Cabinet-resolution holidays
    for sh in &state.synced_holidays {
        if sh.date.starts_with(&year_prefix) && !map.contains_key(&sh.date) {
            map.insert(
                sh.date.clone(),
                HolidayEntry {
                    date: sh.date.clone(),
                    name: sh.name.clone(),
                    is_custom: false,
                    is_compensatory: sh.name.contains("ชดเชย"),
                    is_synced: true,
                    is_suspended: false,
                },
            );
        }
    }

    for ov in &state.modified_holidays {
        if ov.date.starts_with(&year_prefix) {
            if let Some(entry) = map.get_mut(&ov.date) {
                entry.name = ov.name.clone();
                entry.is_custom = true;
            }
        }
    }

    for ch in &state.custom_added_holidays {
        if ch.date.starts_with(&year_prefix) {
            map.insert(
                ch.date.clone(),
                HolidayEntry {
                    date: ch.date.clone(),
                    name: ch.name.clone(),
                    is_custom: true,
                    is_compensatory: false,
                    is_synced: false,
                    is_suspended: false,
                },
            );
        }
    }

    for del in &state.deleted_holidays {
        if let Some(entry) = map.get_mut(del) {
            entry.is_suspended = true;
        }
    }

    map
}

/// Builds active (non-suspended) holidays for a year used in appointment calculations.
pub fn build_year_holidays(year: i32, state: &ClinicState) -> BTreeMap<String, HolidayEntry> {
    build_all_year_holidays(year, state)
        .into_iter()
        .filter(|(_, e)| !e.is_suspended)
        .collect()
}

pub fn list_holidays_for_year(year: i32, state: &ClinicState) -> Vec<HolidayEntry> {
    build_year_holidays(year, state).into_values().collect()
}

/// Lists all holidays for a year including suspended ones so Admin/Assistant can re-enable them.
pub fn list_all_holidays_for_year(year: i32, state: &ClinicState) -> Vec<HolidayEntry> {
    build_all_year_holidays(year, state).into_values().collect()
}

pub fn get_holiday_name(date: NaiveDate, state: &ClinicState) -> Option<String> {
    let key = date.format("%Y-%m-%d").to_string();
    let map = build_year_holidays(date.year(), state);
    map.get(&key).map(|e| e.name.clone())
}

pub fn is_closed_day(date: NaiveDate, state: &ClinicState) -> (bool, Option<String>) {
    let key = date.format("%Y-%m-%d").to_string();
    if state.adhoc_open_dates.contains(&key) && !state.suspended_adhoc_dates.contains(&key) {
        return (false, Some("เปิดให้บริการเฉพาะกิจ".to_string()));
    }
    if let Some(hname) = get_holiday_name(date, state) {
        return (true, Some(hname));
    }
    if is_weekend(date) {
        let day_label = match date.weekday() {
            Weekday::Sat => "วันเสาร์",
            Weekday::Sun => "วันอาทิตย์",
            _ => "วันหยุด",
        };
        return (true, Some(day_label.to_string()));
    }
    (false, None)
}

pub fn next_open_working_day(start: NaiveDate, state: &ClinicState) -> NaiveDate {
    let mut d = start;
    for _ in 0..30 {
        if !is_closed_day(d, state).0 {
            return d;
        }
        d += Duration::days(1);
    }
    start
}

pub fn is_last_working_day_of_week(date: NaiveDate, state: &ClinicState) -> bool {
    if is_closed_day(date, state).0 {
        return false;
    }
    let days_left_in_week = 6 - date.weekday().num_days_from_monday();
    for offset in 1..=days_left_in_week {
        let later = date + Duration::days(offset as i64);
        if !is_closed_day(later, state).0 {
            return false;
        }
    }
    true
}

/// Web default date rule:
/// - If today is the last working day of the week AND local time >= 15:00 ICT,
///   automatically advance to the first open working day of next week.
/// - If today is a closed day (weekend/holiday), advance to the next open working day.
///
/// Returns `(resolved_date, auto_switched_to_next_week, optional_notice)`.
pub fn resolve_web_default_date(
    today: NaiveDate,
    hour_ict: u32,
    state: &ClinicState,
) -> (NaiveDate, bool, Option<String>) {
    if is_last_working_day_of_week(today, state) && hour_ict >= 15 {
        let days_to_next_monday = 7 - today.weekday().num_days_from_monday();
        let next_monday = today + Duration::days(days_to_next_monday as i64);
        let target = next_open_working_day(next_monday, state);
        let msg = format!(
            "หลัง 15:00 น. ของวันทำงานสุดท้ายของสัปดาห์ — แสดงสัปดาห์หน้าอัตโนมัติ ({})",
            format_thai_date(target)
        );
        return (target, true, Some(msg));
    }

    if is_closed_day(today, state).0 {
        let target = next_open_working_day(today, state);
        let msg = format!(
            "วันนี้คลินิกปิดทำการ — แสดงวันทำการถัดไปอัตโนมัติ ({})",
            format_thai_date(target)
        );
        return (target, false, Some(msg));
    }

    (today, false, None)
}

/// E-Ink default date rule:
/// - Every day at/after 15:00 ICT, switch to the next open working day (strictly > today).
/// - Before 15:00 ICT on an open day, show today; on a closed day, show the next open day.
pub fn resolve_eink_display_date(
    today: NaiveDate,
    hour_ict: u32,
    state: &ClinicState,
) -> (NaiveDate, bool) {
    if hour_ict >= 15 {
        (next_open_working_day(today + Duration::days(1), state), true)
    } else if is_closed_day(today, state).0 {
        (next_open_working_day(today, state), true)
    } else {
        (today, false)
    }
}

const THAI_MONTHS: [&str; 12] = [
    "ม.ค.", "ก.พ.", "มี.ค.", "เม.ย.", "พ.ค.", "มิ.ย.",
    "ก.ค.", "ส.ค.", "ก.ย.", "ต.ค.", "พ.ย.", "ธ.ค.",
];

pub fn format_thai_weekday(date: NaiveDate) -> &'static str {
    match date.weekday() {
        Weekday::Mon => "จ.",
        Weekday::Tue => "อ.",
        Weekday::Wed => "พ.",
        Weekday::Thu => "พฤ.",
        Weekday::Fri => "ศ.",
        Weekday::Sat => "ส.",
        Weekday::Sun => "อา.",
    }
}

pub fn format_thai_date(date: NaiveDate) -> String {
    let wd = format_thai_weekday(date);
    let m = THAI_MONTHS[(date.month() - 1) as usize];
    let be = date.year() + 543;
    format!("{wd} {} {m} {be}", date.day())
}

pub fn format_thai_date_short(date: NaiveDate) -> String {
    let wd = format_thai_weekday(date);
    let m = THAI_MONTHS[(date.month() - 1) as usize];
    let be2 = (date.year() + 543) % 100;
    format!("{wd} {} {m} {be2:02}", date.day())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::CustomHoliday;

    #[test]
    fn songkran_is_closed() {
        let state = ClinicState::default();
        let d = NaiveDate::from_ymd_opt(2026, 4, 13).unwrap();
        let (closed, reason) = is_closed_day(d, &state);
        assert!(closed);
        assert_eq!(reason.as_deref(), Some("วันสงกรานต์"));
    }

    #[test]
    fn adhoc_open_overrides_weekend_unless_suspended() {
        let mut state = ClinicState::default();
        state.adhoc_open_dates.push("2026-06-06".to_string());
        let sat = NaiveDate::from_ymd_opt(2026, 6, 6).unwrap();
        assert!(!is_closed_day(sat, &state).0);

        state.suspended_adhoc_dates.push("2026-06-06".to_string());
        assert!(is_closed_day(sat, &state).0);
    }

    #[test]
    fn suspended_holiday_stays_in_all_list_but_clinic_opens() {
        let mut state = ClinicState::default();
        let d = NaiveDate::from_ymd_opt(2026, 4, 13).unwrap();
        assert!(is_closed_day(d, &state).0);

        let suspended = state
            .toggle_suspend_holiday("2026-04-13", "admin", "2026-01-01T00:00:00+07:00".into())
            .unwrap();
        assert!(suspended);
        assert!(!is_closed_day(d, &state).0);

        let all = list_all_holidays_for_year(2026, &state);
        assert!(all.iter().any(|h| h.date == "2026-04-13" && h.is_suspended));

        let resumed = state
            .toggle_suspend_holiday("2026-04-13", "admin", "2026-01-01T00:01:00+07:00".into())
            .unwrap();
        assert!(!resumed);
        assert!(is_closed_day(d, &state).0);
    }

    #[test]
    fn synced_cabinet_holiday_is_respected_unless_deleted() {
        let mut state = ClinicState::default();
        state.synced_holidays.push(CustomHoliday {
            date: "2027-06-04".to_string(),
            name: "วันหยุดพิเศษตามมติ ครม.".to_string(),
        });
        let d = NaiveDate::from_ymd_opt(2027, 6, 4).unwrap();
        let (closed, reason) = is_closed_day(d, &state);
        assert!(closed);
        assert_eq!(reason.as_deref(), Some("วันหยุดพิเศษตามมติ ครม."));
    }

    #[test]
    fn eink_after_15_switches_to_next_open_day() {
        let state = ClinicState::default();
        let tue = NaiveDate::from_ymd_opt(2026, 6, 2).unwrap();
        let (before, is_next_before) = resolve_eink_display_date(tue, 10, &state);
        assert_eq!(before, tue);
        assert!(!is_next_before);

        let (after, is_next_after) = resolve_eink_display_date(tue, 15, &state);
        assert_eq!(after, NaiveDate::from_ymd_opt(2026, 6, 4).unwrap());
        assert!(is_next_after);
    }

    #[test]
    fn friday_after_15_switches_to_next_week() {
        let state = ClinicState::default();
        let fri = NaiveDate::from_ymd_opt(2026, 6, 5).unwrap();
        let (resolved, switched, notice) = resolve_web_default_date(fri, 15, &state);
        assert!(switched);
        assert_eq!(resolved, NaiveDate::from_ymd_opt(2026, 6, 8).unwrap());
        assert!(notice.is_some());
    }
}
