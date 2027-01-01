#![forbid(unsafe_code)]
//! Pure-Rust Thai Public & Cabinet-Resolution Holiday Synchronizer + Automatic Backup Manager.
//! Parses Google Calendar's official Thai Public Holidays ICS feed, filters out non-government
//! cultural observances, merges upcoming holidays (current year + 2 years ahead) non-destructively
//! into clinic_state.json, and maintains rotating backups under backups/.

use chrono::{Datelike, FixedOffset, NaiveDate, Utc};
use rjvax_core::state::{sanitize_label, MAX_HOLIDAY_NAME_LEN, MAX_SYNCED_HOLIDAYS};
use rjvax_core::{ClinicState, CustomHoliday};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;

/// Cultural/commercial observances that appear in public calendars but are NOT Thai government holidays.
const NON_GOV_OBSERVANCES: &[&str] = &[
    "วาเลนไทน์",
    "ฮาโลวีน",
    "คริสต์มาส",
    "ตรุษจีน",
    "วันเด็ก",
    "วันครู",
    "วันสตรี",
    "วันลอยกระทง",
    "วันพืชมงคล",
    "วันภาษาไทย",
    "วันวิทยาศาสตร์",
    "วันเอดส์",
    "วันสิ่งแวดล้อม",
    "วันงดสูบบุหรี่",
    "วันต่อต้านยาเสพติด",
    "วันสุนทรภู่",
    "Valentine",
    "Halloween",
    "Christmas",
    "Chinese New Year",
];

fn is_non_gov_observance(summary: &str) -> bool {
    let lower = summary.to_lowercase();
    NON_GOV_OBSERVANCES
        .iter()
        .any(|kw| summary.contains(kw) || lower.contains(&kw.to_lowercase()))
}

fn unfold_ics_lines(raw: &str) -> Vec<String> {
    let mut unfolded: Vec<String> = Vec::new();
    for line in raw.lines() {
        let trimmed_end = line.trim_end_matches('\r');
        if trimmed_end.starts_with(' ') || trimmed_end.starts_with('\t') {
            match unfolded.last_mut() {
                Some(last) => last.push_str(trimmed_end.trim_start()),
                None => unfolded.push(trimmed_end.to_string()),
            }
        } else {
            unfolded.push(trimmed_end.to_string());
        }
    }
    unfolded
}

fn parse_ics_date(val: &str) -> Option<NaiveDate> {
    let digits: String = val.chars().take(8).collect();
    if digits.len() != 8 {
        return None;
    }
    NaiveDate::parse_from_str(&digits, "%Y%m%d").ok()
}

fn parse_thai_holidays_ics(raw: &str, min_year: i32, max_year: i32) -> Vec<CustomHoliday> {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let mut in_event = false;
    let mut cur_date: Option<NaiveDate> = None;
    let mut cur_summary: Option<String> = None;
    let mut is_observance_desc = false;

    for line in unfold_ics_lines(raw) {
        if line == "BEGIN:VEVENT" {
            in_event = true;
            cur_date = None;
            cur_summary = None;
            is_observance_desc = false;
            continue;
        }
        if line == "END:VEVENT" {
            let was_in_event = in_event;
            in_event = false;
            if let (true, Some(dt), Some(sum)) = (was_in_event, cur_date, cur_summary.take()) {
                let in_range = dt.year() >= min_year && dt.year() <= max_year;
                let is_gov = !is_observance_desc && !is_non_gov_observance(&sum);
                if in_range && is_gov {
                    let clean_res = sanitize_label(&sum, MAX_HOLIDAY_NAME_LEN);
                    if let Ok(clean_name) = clean_res {
                        map.insert(dt.format("%Y-%m-%d").to_string(), clean_name);
                    }
                }
            }
            continue;
        }
        if !in_event {
            continue;
        }
        if let Some(rest) = line.strip_prefix("DTSTART") {
            cur_date = rest.split_once(':').and_then(|(_, val)| parse_ics_date(val));
        } else if let Some(val) = line.strip_prefix("SUMMARY:") {
            let unescaped = val
                .replace("\\,", ",")
                .replace("\\;", ";")
                .replace("\\n", " ");
            cur_summary = Some(unescaped);
        } else if let Some(val) = line.strip_prefix("DESCRIPTION:") {
            // Google Calendar labels non-statutory days as "Observance"
            if val.contains("Observance") && !val.contains("Public holiday") {
                is_observance_desc = true;
            }
        }
    }

    map.into_iter()
        .take(MAX_SYNCED_HOLIDAYS)
        .map(|(date, name)| CustomHoliday { date, name })
        .collect()
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let state_path = args.get(1).map(|s| s.as_str()).unwrap_or("clinic_state.json");
    let ics_path = args.get(2).map(|s| s.as_str()).unwrap_or("/tmp/th_holidays.ics");
    let backup_dir = args.get(3).map(|s| s.as_str()).unwrap_or("backups");

    let mut state = fs::read_to_string(state_path)
        .ok()
        .and_then(|s| ClinicState::from_json(&s).ok())
        .unwrap_or_default();

    let ict = FixedOffset::east_opt(7 * 3600).expect("valid ICT offset");
    let now = Utc::now().with_timezone(&ict);
    let now_iso = now.format("%Y-%m-%dT%H:%M:%S+07:00").to_string();
    let min_year = now.year();
    let max_year = now.year() + 2;

    // 1. Always create backup snapshot BEFORE mutating clinic_state.json
    if let Err(e) = fs::create_dir_all(backup_dir) {
        eprintln!("Warning: could not create backup dir {backup_dir}: {e}");
    } else if let Ok(pretty_before) = state.to_json_pretty() {
        let latest_bak = Path::new(backup_dir).join("clinic_state_latest_backup.json");
        let monthly_bak = Path::new(backup_dir)
            .join(format!("clinic_state_{}.json", now.format("%Y-%m")));
        let _ = fs::write(&latest_bak, &pretty_before);
        let _ = fs::write(&monthly_bak, &pretty_before);
    }

    // 2. Parse official Thai ICS feed if available
    let ics_raw = match fs::read_to_string(ics_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Warning: could not read ICS feed at {ics_path}: {e}");
            return;
        }
    };

    let parsed = parse_thai_holidays_ics(&ics_raw, min_year, max_year);
    if parsed.is_empty() {
        eprintln!("Warning: parsed 0 holidays from {ics_path}; keeping existing state intact");
        return;
    }

    let changed = state.synced_holidays != parsed;
    state.synced_holidays = parsed;
    state.last_holiday_sync = Some(now_iso.clone());

    if changed {
        let count = state.synced_holidays.len();
        state.push_log(
            now_iso.clone(),
            "system",
            "AUTO_SYNC_HOLIDAYS",
            format!("อัปเดตวันหยุดราชการและวันหยุดพิเศษล่วงหน้า ({min_year}-{max_year}) รวม {count} วัน"),
        );
    } else {
        state.updated_at = now_iso;
    }

    let pretty_after = state
        .to_json_pretty()
        .expect("Failed to serialize clinic_state.json");
    fs::write(state_path, &pretty_after).expect("Failed to write clinic_state.json");

    // Refresh latest backup with the newly synced state
    let latest_bak = Path::new(backup_dir).join("clinic_state_latest_backup.json");
    let _ = fs::write(&latest_bak, &pretty_after);

    println!(
        "Synced {} Thai holidays ({}-{}) and saved backup in {}/",
        state.synced_holidays.len(),
        min_year,
        max_year,
        backup_dir
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_public_and_cabinet_holidays_while_filtering_observances() {
        let sample = "\
BEGIN:VCALENDAR\r\n\
BEGIN:VEVENT\r\n\
DTSTART;VALUE=DATE:20270604\r\n\
SUMMARY:วันหยุดพิเศษตามมติ ครม.\r\n\
DESCRIPTION:Public holiday\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART;VALUE=DATE:20270214\r\n\
SUMMARY:วันวาเลนไทน์\r\n\
DESCRIPTION:Observance\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

        let list = parse_thai_holidays_ics(sample, 2027, 2029);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].date, "2027-06-04");
        assert_eq!(list[0].name, "วันหยุดพิเศษตามมติ ครม.");
    }
}
