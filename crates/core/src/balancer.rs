use crate::holidays::{format_thai_date, format_thai_weekday, is_closed_day};
use crate::state::ClinicState;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BalanceMode {
    Max2, // Repeat <= 2 days per weekday
    Max1, // Try no repeat weekday
    None, // Shift only past closed days
}

impl BalanceMode {
    pub fn parse(s: &str) -> Self {
        match s {
            "max_1" => Self::Max1,
            "none" => Self::None,
            _ => Self::Max2,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Max2 => "max_2",
            Self::Max1 => "max_1",
            Self::None => "none",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IntervalGroup {
    ShortTerm,
    LongTerm,
    Occasional, // Separated at bottom of table (7 days & 7 months)
}

#[derive(Debug, Clone, Copy)]
pub struct IntervalSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub group: IntervalGroup,
    pub days: i64,
    pub months: u32,
}

/// Primary intervals first, followed by less-frequent 7 days & 7 months separated at the bottom.
pub const INTERVAL_SPECS: &[IntervalSpec] = &[
    // 1. Primary Short-term Follow-up
    IntervalSpec {
        id: "fu1",
        label: "ครั้งที่ 1 (3-5 วัน)",
        group: IntervalGroup::ShortTerm,
        days: 3,
        months: 0,
    },
    IntervalSpec {
        id: "fu2",
        label: "ครั้งที่ 2 (10-14 วัน)",
        group: IntervalGroup::ShortTerm,
        days: 10,
        months: 0,
    },
    // 2. Primary Long-term Vaccine Series
    IntervalSpec {
        id: "1m",
        label: "1 เดือน",
        group: IntervalGroup::LongTerm,
        days: 0,
        months: 1,
    },
    IntervalSpec {
        id: "2m",
        label: "2 เดือน",
        group: IntervalGroup::LongTerm,
        days: 0,
        months: 2,
    },
    IntervalSpec {
        id: "3m",
        label: "3 เดือน",
        group: IntervalGroup::LongTerm,
        days: 0,
        months: 3,
    },
    IntervalSpec {
        id: "6m",
        label: "6 เดือน",
        group: IntervalGroup::LongTerm,
        days: 0,
        months: 6,
    },
    IntervalSpec {
        id: "1y",
        label: "1 ปี",
        group: IntervalGroup::LongTerm,
        days: 0,
        months: 12,
    },
    // 3. Occasional / Less-Frequent Intervals (Bottom of Table)
    IntervalSpec {
        id: "d7",
        label: "7 วัน",
        group: IntervalGroup::Occasional,
        days: 7,
        months: 0,
    },
    IntervalSpec {
        id: "7m",
        label: "7 เดือน",
        group: IntervalGroup::Occasional,
        days: 0,
        months: 7,
    },
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppointmentItem {
    pub id: String,
    pub label: String,
    pub group: IntervalGroup,
    pub base_date: String,
    pub target_date: String,
    pub thai_display: String,
    pub weekday_short: String,
    pub shifted_days: i64,
    pub note: String,
    pub is_adhoc_open: bool,
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_y, next_m) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    NaiveDate::from_ymd_opt(next_y, next_m, 1)
        .unwrap()
        .pred_opt()
        .unwrap()
        .day()
}

pub fn add_months_clamped(base: NaiveDate, months: u32) -> NaiveDate {
    let total_months = (base.month() - 1) + months;
    let target_year = base.year() + (total_months / 12) as i32;
    let target_month = (total_months % 12) + 1;
    let max_day = days_in_month(target_year, target_month);
    let target_day = base.day().min(max_day);
    NaiveDate::from_ymd_opt(target_year, target_month, target_day).unwrap()
}

pub fn calculate_appointments(
    start_date: NaiveDate,
    state: &ClinicState,
    mode_override: Option<BalanceMode>,
) -> Vec<AppointmentItem> {
    let mode = mode_override.unwrap_or_else(|| BalanceMode::parse(&state.balance_mode));
    let mut weekday_counts: HashMap<Weekday, usize> = HashMap::new();
    let mut results = Vec::with_capacity(INTERVAL_SPECS.len());

    let max_repeats = match mode {
        BalanceMode::Max2 => 2,
        BalanceMode::Max1 => 1,
        BalanceMode::None => usize::MAX,
    };

    for spec in INTERVAL_SPECS {
        let base = if spec.months > 0 {
            add_months_clamped(start_date, spec.months)
        } else {
            start_date + Duration::days(spec.days)
        };

        let mut candidate = base;
        let mut shift_reasons: Vec<String> = Vec::new();
        let mut attempts = 0;

        // Pass 1: Shift forward past closed days (weekends/holidays unless ad-hoc open)
        loop {
            let (closed, reason) = is_closed_day(candidate, state);
            if !closed {
                break;
            }
            if let Some(r) = reason {
                if shift_reasons.is_empty() {
                    shift_reasons.push(format!("เลื่อนจาก{}", r));
                }
            }
            candidate += Duration::days(1);
            attempts += 1;
            if attempts > 30 {
                break;
            }
        }

        // Pass 2: Load balancing for monthly/yearly intervals (including 7m after primary series)
        let should_balance = spec.months > 0 && mode != BalanceMode::None;
        if should_balance {
            let mut bal_candidate = candidate;
            let mut bal_steps = 0;
            while *weekday_counts.get(&bal_candidate.weekday()).unwrap_or(&0) >= max_repeats
                && bal_steps < 14
            {
                bal_candidate += Duration::days(1);
                bal_steps += 1;
                while is_closed_day(bal_candidate, state).0 {
                    bal_candidate += Duration::days(1);
                    bal_steps += 1;
                    if bal_steps >= 14 {
                        break;
                    }
                }
            }
            if bal_candidate != candidate && !is_closed_day(bal_candidate, state).0 {
                shift_reasons.push("เกลี่ยวันนัด".to_string());
                candidate = bal_candidate;
            }
        }

        if spec.months > 0 {
            *weekday_counts.entry(candidate.weekday()).or_insert(0) += 1;
        }

        let (_, final_reason) = is_closed_day(candidate, state);
        let is_adhoc_open = final_reason.as_deref() == Some("เปิดให้บริการเฉพาะกิจ");
        let shifted_days = (candidate - base).num_days();

        let note = if is_adhoc_open {
            "เปิดให้บริการเฉพาะกิจ".to_string()
        } else if shifted_days == 0 {
            "ตรงตามกำหนด".to_string()
        } else if shift_reasons.is_empty() {
            format!("เลื่อน +{} วัน", shifted_days)
        } else {
            format!("{} (+{} วัน)", shift_reasons.join(" • "), shifted_days)
        };

        results.push(AppointmentItem {
            id: spec.id.to_string(),
            label: spec.label.to_string(),
            group: spec.group,
            base_date: base.format("%Y-%m-%d").to_string(),
            target_date: candidate.format("%Y-%m-%d").to_string(),
            thai_display: format_thai_date(candidate),
            weekday_short: format_thai_weekday(candidate).to_string(),
            shifted_days,
            note,
            is_adhoc_open,
        });
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seven_days_and_seven_months_are_at_bottom_of_table() {
        let state = ClinicState::default();
        let start = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
        let items = calculate_appointments(start, &state, None);
        assert_eq!(items.len(), 9);
        assert_eq!(items[7].id, "d7");
        assert_eq!(items[7].group, IntervalGroup::Occasional);
        assert_eq!(items[8].id, "7m");
        assert_eq!(items[8].group, IntervalGroup::Occasional);
    }

    #[test]
    fn month_clamp_handles_end_of_month() {
        let jan31 = NaiveDate::from_ymd_opt(2027, 1, 31).unwrap();
        let feb = add_months_clamped(jan31, 1);
        assert_eq!(feb, NaiveDate::from_ymd_opt(2027, 2, 28).unwrap());
    }
}
