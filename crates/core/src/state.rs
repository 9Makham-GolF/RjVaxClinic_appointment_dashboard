use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

pub const DEFAULT_ADMIN_HASH: &str = "ab7ac7538d39134ea0e5ad4456fb1475223ce29d3968a1d876ca6f2a843b3dfc";
pub const DEFAULT_CLINIC_NAME: &str = "คลินิกวัคซีนผู้ใหญ่ครบวงจร โรงพยาบาลราชวิถี";
pub const MAX_HOLIDAY_NAME_LEN: usize = 80;
pub const MAX_CUSTOM_HOLIDAYS: usize = 200;
pub const MAX_SYNCED_HOLIDAYS: usize = 400;
pub const MAX_ADHOC_DATES: usize = 200;
pub const MAX_AUDIT_LOGS: usize = 200;
pub const MAX_PASSKEYS: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomHoliday {
    pub date: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HolidayOverride {
    pub date: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogEntry {
    pub timestamp: String,
    pub actor: String,
    pub action: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PasskeyCredential {
    pub id: String,
    pub label: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdminAuthConfig {
    pub username: String,
    pub password_hash: String,
    #[serde(default)]
    pub totp_enabled: bool,
    #[serde(default)]
    pub totp_secret_base32: String,
    #[serde(default)]
    pub passkeys: Vec<PasskeyCredential>,
}

impl Default for AdminAuthConfig {
    fn default() -> Self {
        Self {
            username: "admin".to_string(),
            password_hash: DEFAULT_ADMIN_HASH.to_string(),
            totp_enabled: false,
            totp_secret_base32: String::new(),
            passkeys: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClinicState {
    pub version: String,
    pub updated_at: String,
    pub clinic: String,
    pub balance_mode: String,
    #[serde(default)]
    pub adhoc_open_dates: Vec<String>,
    #[serde(default)]
    pub synced_holidays: Vec<CustomHoliday>,
    #[serde(default)]
    pub last_holiday_sync: Option<String>,
    #[serde(default)]
    pub custom_added_holidays: Vec<CustomHoliday>,
    #[serde(default)]
    pub modified_holidays: Vec<HolidayOverride>,
    #[serde(default)]
    pub deleted_holidays: Vec<String>,
    #[serde(default)]
    pub holiday_logs: Vec<AuditLogEntry>,
    #[serde(default)]
    pub admin_auth: AdminAuthConfig,
}

impl Default for ClinicState {
    fn default() -> Self {
        Self {
            version: "4.0.0".to_string(),
            updated_at: "2027-01-01T15:00:00+07:00".to_string(),
            clinic: DEFAULT_CLINIC_NAME.to_string(),
            balance_mode: "max_2".to_string(),
            adhoc_open_dates: vec![],
            synced_holidays: vec![],
            last_holiday_sync: None,
            custom_added_holidays: vec![],
            modified_holidays: vec![],
            deleted_holidays: vec![],
            holiday_logs: vec![],
            admin_auth: AdminAuthConfig::default(),
        }
    }
}

pub fn validate_iso_date(date: &str) -> Result<String, &'static str> {
    let trimmed = date.trim();
    let parsed = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
        .map_err(|_| "รูปแบบวันที่ไม่ถูกต้อง (ต้องเป็น YYYY-MM-DD)")?;
    if !(2025..=2040).contains(&parsed.year()) {
        return Err("ปีต้องอยู่ระหว่าง ค.ศ. 2025 ถึง 2040");
    }
    Ok(parsed.format("%Y-%m-%d").to_string())
}

pub fn sanitize_label(input: &str, max_chars: usize) -> Result<String, &'static str> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(max_chars)
        .collect();
    if cleaned.is_empty() {
        return Err("กรุณากรอกข้อความให้ครบถ้วน");
    }
    Ok(cleaned)
}

impl ClinicState {
    pub fn from_json(json_str: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json_str)
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn push_log(&mut self, timestamp: String, actor: &str, action: &str, detail: String) {
        self.updated_at = timestamp.clone();
        self.holiday_logs.insert(
            0,
            AuditLogEntry {
                timestamp,
                actor: actor.to_string(),
                action: action.to_string(),
                detail,
            },
        );
        if self.holiday_logs.len() > MAX_AUDIT_LOGS {
            self.holiday_logs.truncate(MAX_AUDIT_LOGS);
        }
    }

    pub fn add_holiday(
        &mut self,
        date: &str,
        name: &str,
        timestamp: String,
    ) -> Result<(), &'static str> {
        let valid_date = validate_iso_date(date)?;
        let valid_name = sanitize_label(name, MAX_HOLIDAY_NAME_LEN)?;
        if self.custom_added_holidays.len() >= MAX_CUSTOM_HOLIDAYS {
            return Err("จำนวนวันหยุดกำหนดเองถึงขีดจำกัดแล้ว");
        }
        self.deleted_holidays.retain(|d| d != &valid_date);
        self.custom_added_holidays.retain(|h| h.date != valid_date);
        self.custom_added_holidays.push(CustomHoliday {
            date: valid_date.clone(),
            name: valid_name.clone(),
        });
        self.custom_added_holidays.sort_by(|a, b| a.date.cmp(&b.date));
        self.push_log(
            timestamp,
            "admin",
            "ADD_HOLIDAY",
            format!("เพิ่มวันหยุด {valid_date}: {valid_name}"),
        );
        Ok(())
    }

    pub fn delete_holiday(&mut self, date: &str, timestamp: String) -> Result<(), &'static str> {
        let valid_date = validate_iso_date(date)?;
        self.custom_added_holidays.retain(|h| h.date != valid_date);
        self.modified_holidays.retain(|h| h.date != valid_date);
        if !self.deleted_holidays.contains(&valid_date) {
            self.deleted_holidays.push(valid_date.clone());
        }
        self.push_log(
            timestamp,
            "admin",
            "DELETE_HOLIDAY",
            format!("ลบวันหยุด {valid_date}"),
        );
        Ok(())
    }

    pub fn toggle_adhoc_open(
        &mut self,
        date: &str,
        timestamp: String,
    ) -> Result<bool, &'static str> {
        let valid_date = validate_iso_date(date)?;
        if let Some(pos) = self.adhoc_open_dates.iter().position(|d| d == &valid_date) {
            self.adhoc_open_dates.remove(pos);
            self.push_log(
                timestamp,
                "admin",
                "REMOVE_ADHOC",
                format!("ยกเลิกวันเปิดเฉพาะกิจ {valid_date}"),
            );
            Ok(false)
        } else {
            if self.adhoc_open_dates.len() >= MAX_ADHOC_DATES {
                return Err("จำนวนวันเปิดเฉพาะกิจถึงขีดจำกัดแล้ว");
            }
            self.adhoc_open_dates.push(valid_date.clone());
            self.adhoc_open_dates.sort();
            self.push_log(
                timestamp,
                "admin",
                "ADD_ADHOC",
                format!("เปิดให้บริการเฉพาะกิจ {valid_date}"),
            );
            Ok(true)
        }
    }

    pub fn add_passkey(
        &mut self,
        id: String,
        label: &str,
        timestamp: String,
    ) -> Result<(), &'static str> {
        let clean_id = id.trim().to_string();
        if clean_id.is_empty() || clean_id.len() > 256 {
            return Err("รหัส Passkey ไม่ถูกต้อง");
        }
        if self.admin_auth.passkeys.len() >= MAX_PASSKEYS {
            return Err("ลงทะเบียน Passkey ครบจำนวนสูงสุดแล้ว (10 รายการ)");
        }
        let clean_label = sanitize_label(label, 60).unwrap_or_else(|_| "อุปกรณ์ Admin".to_string());
        self.admin_auth.passkeys.retain(|p| p.id != clean_id);
        self.admin_auth.passkeys.push(PasskeyCredential {
            id: clean_id,
            label: clean_label.clone(),
            created_at: timestamp.clone(),
        });
        self.push_log(
            timestamp,
            "admin",
            "ADD_PASSKEY",
            format!("ลงทะเบียน Passkey / Biometrics: {clean_label}"),
        );
        Ok(())
    }

    pub fn remove_passkey(&mut self, id: &str, timestamp: String) {
        let before = self.admin_auth.passkeys.len();
        self.admin_auth.passkeys.retain(|p| p.id != id);
        if self.admin_auth.passkeys.len() != before {
            self.push_log(
                timestamp,
                "admin",
                "REMOVE_PASSKEY",
                "ลบ Passkey / Biometrics ออกจากระบบ".to_string(),
            );
        }
    }
}
