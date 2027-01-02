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
pub const MAX_ASSISTANTS: usize = 20;
pub const MAX_ASSISTANT_PASSKEYS: usize = 5;

fn default_true() -> bool {
    true
}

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
    #[serde(default)]
    pub public_key_spki: String,
    #[serde(default)]
    pub alg: i32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub device_info: String,
    #[serde(default)]
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssistantUser {
    pub username: String,
    pub display_name: String,
    pub password_hash: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub created_at: String,
    #[serde(default)]
    pub last_login_at: Option<String>,
    #[serde(default)]
    pub passkeys: Vec<PasskeyCredential>,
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
    #[serde(default)]
    pub assistants: Vec<AssistantUser>,
}

impl Default for AdminAuthConfig {
    fn default() -> Self {
        Self {
            username: "admin".to_string(),
            password_hash: DEFAULT_ADMIN_HASH.to_string(),
            totp_enabled: false,
            totp_secret_base32: String::new(),
            passkeys: vec![],
            assistants: vec![],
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
    pub suspended_adhoc_dates: Vec<String>,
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
            version: "4.6.2".to_string(),
            updated_at: "2027-01-01T15:00:00+07:00".to_string(),
            clinic: DEFAULT_CLINIC_NAME.to_string(),
            balance_mode: "max_2".to_string(),
            adhoc_open_dates: vec![],
            suspended_adhoc_dates: vec![],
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

pub fn sanitize_username(input: &str) -> Result<String, &'static str> {
    let lower = input.trim().to_lowercase();
    if lower.len() < 3 || lower.len() > 32 {
        return Err("ชื่อผู้ใช้ต้องยาว 3-32 ตัวอักษร");
    }
    if lower == "admin" || lower == "system" {
        return Err("ไม่สามารถใช้ชื่อผู้ใช้สงวน (admin / system) ได้");
    }
    if !lower
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' || c == '.')
    {
        return Err("ชื่อผู้ใช้ใช้ได้เฉพาะ a-z, 0-9, _, -, . เท่านั้น");
    }
    Ok(lower)
}

fn actor_suffix(actor: &str) -> String {
    if actor == "admin" || actor.is_empty() {
        String::new()
    } else {
        format!(" (โดย {actor})")
    }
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
        self.add_holiday_by(date, name, "admin", timestamp)
    }

    pub fn add_holiday_by(
        &mut self,
        date: &str,
        name: &str,
        actor: &str,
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
        let suf = actor_suffix(actor);
        self.push_log(
            timestamp,
            actor,
            "ADD_HOLIDAY",
            format!("เพิ่มวันหยุด {valid_date}: {valid_name}{suf}"),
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

    /// Suspends or re-enables a holiday without deleting it from the list.
    /// Returns `Ok(true)` if now suspended, `Ok(false)` if re-enabled.
    pub fn toggle_suspend_holiday(
        &mut self,
        date: &str,
        actor: &str,
        timestamp: String,
    ) -> Result<bool, &'static str> {
        let valid_date = validate_iso_date(date)?;
        let suf = actor_suffix(actor);
        if let Some(pos) = self.deleted_holidays.iter().position(|d| d == &valid_date) {
            self.deleted_holidays.remove(pos);
            self.push_log(
                timestamp,
                actor,
                "RESUME_HOLIDAY",
                format!("กลับมาเปิดใช้วันหยุด {valid_date}{suf}"),
            );
            Ok(false)
        } else {
            self.deleted_holidays.push(valid_date.clone());
            self.deleted_holidays.sort();
            self.push_log(
                timestamp,
                actor,
                "SUSPEND_HOLIDAY",
                format!("ระงับวันหยุด {valid_date}{suf}"),
            );
            Ok(true)
        }
    }

    pub fn toggle_adhoc_open(
        &mut self,
        date: &str,
        timestamp: String,
    ) -> Result<bool, &'static str> {
        let valid_date = validate_iso_date(date)?;
        if self.adhoc_open_dates.contains(&valid_date) {
            self.remove_adhoc_open_by(&valid_date, "admin", timestamp)?;
            Ok(false)
        } else {
            self.add_adhoc_open_by(&valid_date, "admin", timestamp)?;
            Ok(true)
        }
    }

    pub fn add_adhoc_open_by(
        &mut self,
        date: &str,
        actor: &str,
        timestamp: String,
    ) -> Result<(), &'static str> {
        let valid_date = validate_iso_date(date)?;
        if self.adhoc_open_dates.contains(&valid_date) {
            self.suspended_adhoc_dates.retain(|d| d != &valid_date);
            return Err("วันที่นี้มีอยู่ในรายการวันเปิดเฉพาะกิจแล้ว");
        }
        if self.adhoc_open_dates.len() >= MAX_ADHOC_DATES {
            return Err("จำนวนวันเปิดเฉพาะกิจถึงขีดจำกัดแล้ว");
        }
        self.adhoc_open_dates.push(valid_date.clone());
        self.adhoc_open_dates.sort();
        self.suspended_adhoc_dates.retain(|d| d != &valid_date);
        let suf = actor_suffix(actor);
        self.push_log(
            timestamp,
            actor,
            "ADD_ADHOC",
            format!("เพิ่มวันเปิดให้บริการเฉพาะกิจ {valid_date}{suf}"),
        );
        Ok(())
    }

    /// Suspends or re-enables an ad-hoc open date while keeping it in the list.
    /// Returns `Ok(true)` if now suspended, `Ok(false)` if re-enabled.
    pub fn toggle_suspend_adhoc_open(
        &mut self,
        date: &str,
        actor: &str,
        timestamp: String,
    ) -> Result<bool, &'static str> {
        let valid_date = validate_iso_date(date)?;
        if !self.adhoc_open_dates.contains(&valid_date) {
            return Err("ไม่พบวันเปิดเฉพาะกิจนี้ในรายการ");
        }
        let suf = actor_suffix(actor);
        if let Some(pos) = self
            .suspended_adhoc_dates
            .iter()
            .position(|d| d == &valid_date)
        {
            self.suspended_adhoc_dates.remove(pos);
            self.push_log(
                timestamp,
                actor,
                "RESUME_ADHOC",
                format!("กลับมาเปิดใช้วันเปิดเฉพาะกิจ {valid_date}{suf}"),
            );
            Ok(false)
        } else {
            self.suspended_adhoc_dates.push(valid_date.clone());
            self.suspended_adhoc_dates.sort();
            self.push_log(
                timestamp,
                actor,
                "SUSPEND_ADHOC",
                format!("ระงับวันเปิดเฉพาะกิจ {valid_date}{suf}"),
            );
            Ok(true)
        }
    }

    pub fn remove_adhoc_open_by(
        &mut self,
        date: &str,
        actor: &str,
        timestamp: String,
    ) -> Result<(), &'static str> {
        let valid_date = validate_iso_date(date)?;
        let before = self.adhoc_open_dates.len();
        self.adhoc_open_dates.retain(|d| d != &valid_date);
        self.suspended_adhoc_dates.retain(|d| d != &valid_date);
        if self.adhoc_open_dates.len() != before {
            let suf = actor_suffix(actor);
            self.push_log(
                timestamp,
                actor,
                "REMOVE_ADHOC",
                format!("ลบวันเปิดเฉพาะกิจ {valid_date}{suf}"),
            );
        }
        Ok(())
    }

    pub fn add_passkey_with_key(
        &mut self,
        id: String,
        label: &str,
        public_key_spki: String,
        alg: i32,
        device_info: &str,
        timestamp: String,
    ) -> Result<(), &'static str> {
        let clean_id = id.trim().to_string();
        if clean_id.is_empty() || clean_id.len() > 256 {
            return Err("รหัส Passkey ไม่ถูกต้อง");
        }
        if self.admin_auth.passkeys.len() >= MAX_PASSKEYS {
            return Err("ลงทะเบียนอุปกรณ์ครบจำนวนสูงสุดแล้ว (10 เครื่อง)");
        }
        let clean_label = sanitize_label(label, 60).unwrap_or_else(|_| "อุปกรณ์ Admin".to_string());
        let clean_device = sanitize_label(device_info, 60).unwrap_or_default();
        let clean_spki = public_key_spki.trim().chars().take(1024).collect();
        self.admin_auth.passkeys.retain(|p| p.id != clean_id);
        self.admin_auth.passkeys.push(PasskeyCredential {
            id: clean_id,
            label: clean_label.clone(),
            created_at: timestamp.clone(),
            public_key_spki: clean_spki,
            alg,
            enabled: true,
            device_info: clean_device,
            last_used_at: None,
        });
        self.push_log(
            timestamp,
            "admin",
            "ADD_PASSKEY",
            format!("ลงทะเบียนอุปกรณ์ Admin (Passkey): {clean_label}"),
        );
        Ok(())
    }

    pub fn toggle_passkey_enabled(&mut self, id: &str, timestamp: String) -> Option<bool> {
        let mut new_state = None;
        let mut label = String::new();
        for pk in &mut self.admin_auth.passkeys {
            if pk.id == id {
                pk.enabled = !pk.enabled;
                new_state = Some(pk.enabled);
                label = pk.label.clone();
                break;
            }
        }
        if let Some(enabled) = new_state {
            let status_txt = if enabled {
                format!("เปิดสิทธิ์เข้าสู่ระบบอุปกรณ์: {label}")
            } else {
                format!("ระงับสิทธิ์เข้าสู่ระบบอุปกรณ์: {label}")
            };
            self.push_log(timestamp, "admin", "TOGGLE_PASSKEY", status_txt);
        }
        new_state
    }

    pub fn record_passkey_login(&mut self, id: &str, timestamp: String) {
        let mut label = None;
        for pk in &mut self.admin_auth.passkeys {
            if pk.id == id {
                pk.last_used_at = Some(timestamp.clone());
                label = Some(pk.label.clone());
                break;
            }
        }
        if let Some(lbl) = label {
            self.push_log(
                timestamp,
                "admin",
                "LOGIN_PASSKEY",
                format!("เข้าสู่ระบบ Admin ด้วย Passkey: {lbl}"),
            );
        }
    }

    pub fn remove_passkey(&mut self, id: &str, timestamp: String) {
        let removed_label = self
            .admin_auth
            .passkeys
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.label.clone());
        let before = self.admin_auth.passkeys.len();
        self.admin_auth.passkeys.retain(|p| p.id != id);
        if self.admin_auth.passkeys.len() != before {
            let detail = match removed_label {
                Some(lbl) => format!("ถอนสิทธิ์อุปกรณ์ Admin (Passkey): {lbl}"),
                None => "ถอนสิทธิ์อุปกรณ์ Admin (Passkey)".to_string(),
            };
            self.push_log(timestamp, "admin", "REMOVE_PASSKEY", detail);
        }
    }

    pub fn add_assistant(
        &mut self,
        username: &str,
        display_name: &str,
        password_hash: String,
        timestamp: String,
    ) -> Result<(), &'static str> {
        let clean_user = sanitize_username(username)?;
        let clean_name = sanitize_label(display_name, 60)?;
        if self.admin_auth.assistants.len() >= MAX_ASSISTANTS {
            return Err("จำนวนผู้ช่วยผู้ดูแลระบบถึงขีดจำกัดแล้ว (20 บัญชี)");
        }
        if self
            .admin_auth
            .assistants
            .iter()
            .any(|a| a.username == clean_user)
        {
            return Err("ชื่อผู้ใช้นี้มีอยู่ในระบบแล้ว");
        }
        self.admin_auth.assistants.push(AssistantUser {
            username: clean_user.clone(),
            display_name: clean_name.clone(),
            password_hash,
            enabled: true,
            created_at: timestamp.clone(),
            last_login_at: None,
            passkeys: vec![],
        });
        self.push_log(
            timestamp,
            "admin",
            "ADD_ASSISTANT",
            format!("เพิ่มผู้ช่วยผู้ดูแลระบบ: {clean_name} ({clean_user})"),
        );
        Ok(())
    }

    pub fn toggle_assistant_enabled(&mut self, username: &str, timestamp: String) -> Option<bool> {
        let mut new_state = None;
        let mut label = String::new();
        for a in &mut self.admin_auth.assistants {
            if a.username == username {
                a.enabled = !a.enabled;
                new_state = Some(a.enabled);
                label = format!("{} ({})", a.display_name, a.username);
                break;
            }
        }
        if let Some(enabled) = new_state {
            let msg = if enabled {
                format!("เปิดสิทธิ์ผู้ช่วยผู้ดูแลระบบ: {label}")
            } else {
                format!("ระงับสิทธิ์ผู้ช่วยผู้ดูแลระบบ: {label}")
            };
            self.push_log(timestamp, "admin", "TOGGLE_ASSISTANT", msg);
        }
        new_state
    }

    pub fn remove_assistant(&mut self, username: &str, timestamp: String) {
        let removed_label = self
            .admin_auth
            .assistants
            .iter()
            .find(|a| a.username == username)
            .map(|a| format!("{} ({})", a.display_name, a.username));
        let before = self.admin_auth.assistants.len();
        self.admin_auth.assistants.retain(|a| a.username != username);
        if self.admin_auth.assistants.len() != before {
            let detail = match removed_label {
                Some(lbl) => format!("ลบผู้ช่วยผู้ดูแลระบบ: {lbl}"),
                None => format!("ลบผู้ช่วยผู้ดูแลระบบ: {username}"),
            };
            self.push_log(timestamp, "admin", "REMOVE_ASSISTANT", detail);
        }
    }

    pub fn rename_passkey(
        &mut self,
        id: &str,
        new_label: &str,
        timestamp: String,
    ) -> Result<(), &'static str> {
        let clean = sanitize_label(new_label, 60)?;
        let mut old_label = None;
        for p in &mut self.admin_auth.passkeys {
            if p.id == id {
                old_label = Some(p.label.clone());
                p.label = clean.clone();
                break;
            }
        }
        let Some(prev) = old_label else {
            return Err("ไม่พบอุปกรณ์ที่ต้องการแก้ไขชื่อ");
        };
        if prev != clean {
            self.push_log(
                timestamp,
                "admin",
                "RENAME_PASSKEY",
                format!("เปลี่ยนชื่ออุปกรณ์ Admin: {prev} -> {clean}"),
            );
        }
        Ok(())
    }

    pub fn rename_assistant(
        &mut self,
        username: &str,
        new_display_name: &str,
        timestamp: String,
    ) -> Result<(), &'static str> {
        let clean = sanitize_label(new_display_name, 60)?;
        let mut old_name = None;
        for a in &mut self.admin_auth.assistants {
            if a.username == username {
                old_name = Some(a.display_name.clone());
                a.display_name = clean.clone();
                break;
            }
        }
        let Some(prev) = old_name else {
            return Err("ไม่พบบัญชีผู้ช่วยที่ต้องการแก้ไขชื่อ");
        };
        if prev != clean {
            self.push_log(
                timestamp,
                "admin",
                "RENAME_ASSISTANT",
                format!("เปลี่ยนชื่อผู้ช่วย ({username}): {prev} -> {clean}"),
            );
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_assistant_passkey(
        &mut self,
        username: &str,
        id: String,
        label: &str,
        public_key_spki: String,
        alg: i32,
        device_info: &str,
        timestamp: String,
    ) -> Result<(), &'static str> {
        let trimmed_id = id.trim();
        if trimmed_id.is_empty() || trimmed_id.len() > 512 {
            return Err("ข้อมูล Passkey Credential ID ไม่ถูกต้อง");
        }
        let trimmed_spki = public_key_spki.trim();
        if trimmed_spki.is_empty() || trimmed_spki.len() > 2048 {
            return Err("ไม่พบ Public Key ของอุปกรณ์ (เบราว์เซอร์ไม่รองรับการส่งออกคีย์)");
        }
        // Prevent cross-account credential reuse (Admin or any Assistant)
        if self.admin_auth.passkeys.iter().any(|p| p.id == trimmed_id)
            || self
                .admin_auth
                .assistants
                .iter()
                .any(|a| a.passkeys.iter().any(|p| p.id == trimmed_id))
        {
            return Err("อุปกรณ์นี้ถูกลงทะเบียนในระบบแล้ว");
        }
        let clean_label = if label.trim().is_empty() {
            "อุปกรณ์ผู้ช่วย (Biometrics)".to_string()
        } else {
            sanitize_label(label, 60)?
        };
        let clean_info = sanitize_label(device_info, 80).unwrap_or_else(|_| "ไม่ระบุอุปกรณ์".into());

        let mut owner_display = None;
        for a in &mut self.admin_auth.assistants {
            if a.username == username {
                if !a.enabled {
                    return Err("บัญชีผู้ช่วยนี้ถูกระงับสิทธิ์อยู่");
                }
                if a.passkeys.len() >= MAX_ASSISTANT_PASSKEYS {
                    return Err("ลงทะเบียนอุปกรณ์ได้สูงสุด 5 เครื่องต่อผู้ช่วย 1 คน");
                }
                a.passkeys.push(PasskeyCredential {
                    id: trimmed_id.to_string(),
                    label: clean_label.clone(),
                    public_key_spki: trimmed_spki.to_string(),
                    alg,
                    device_info: clean_info,
                    enabled: true,
                    created_at: timestamp.clone(),
                    last_used_at: None,
                });
                owner_display = Some(a.display_name.clone());
                break;
            }
        }
        let Some(display) = owner_display else {
            return Err("ไม่พบบัญชีผู้ช่วยผู้ดูแลระบบ");
        };
        self.push_log(
            timestamp,
            username,
            "ADD_ASSISTANT_PASSKEY",
            format!("ลงทะเบียน Biometrics ผู้ช่วย {display} ({username}): {clean_label}"),
        );
        Ok(())
    }

    pub fn toggle_assistant_passkey_enabled(
        &mut self,
        username: &str,
        id: &str,
        actor: &str,
        timestamp: String,
    ) -> Option<bool> {
        let mut new_state = None;
        let mut label = String::new();
        for a in &mut self.admin_auth.assistants {
            if a.username == username {
                for p in &mut a.passkeys {
                    if p.id == id {
                        p.enabled = !p.enabled;
                        new_state = Some(p.enabled);
                        label = p.label.clone();
                        break;
                    }
                }
                break;
            }
        }
        if let Some(enabled) = new_state {
            let msg = if enabled {
                format!("เปิดสิทธิ์ Biometrics ผู้ช่วย ({username}): {label}")
            } else {
                format!("ระงับสิทธิ์ Biometrics ผู้ช่วย ({username}): {label}")
            };
            self.push_log(timestamp, actor, "TOGGLE_ASSISTANT_PASSKEY", msg);
        }
        new_state
    }

    pub fn rename_assistant_passkey(
        &mut self,
        username: &str,
        id: &str,
        new_label: &str,
        actor: &str,
        timestamp: String,
    ) -> Result<(), &'static str> {
        let clean = sanitize_label(new_label, 60)?;
        let mut old_label = None;
        for a in &mut self.admin_auth.assistants {
            if a.username == username {
                for p in &mut a.passkeys {
                    if p.id == id {
                        old_label = Some(p.label.clone());
                        p.label = clean.clone();
                        break;
                    }
                }
                break;
            }
        }
        let Some(prev) = old_label else {
            return Err("ไม่พบอุปกรณ์ที่ต้องการแก้ไขชื่อ");
        };
        if prev != clean {
            self.push_log(
                timestamp,
                actor,
                "RENAME_ASSISTANT_PASSKEY",
                format!("เปลี่ยนชื่ออุปกรณ์ผู้ช่วย ({username}): {prev} -> {clean}"),
            );
        }
        Ok(())
    }

    pub fn remove_assistant_passkey(
        &mut self,
        username: &str,
        id: &str,
        actor: &str,
        timestamp: String,
    ) {
        let mut removed = None;
        for a in &mut self.admin_auth.assistants {
            if a.username == username {
                removed = a.passkeys.iter().find(|p| p.id == id).map(|p| p.label.clone());
                a.passkeys.retain(|p| p.id != id);
                break;
            }
        }
        if let Some(lbl) = removed {
            self.push_log(
                timestamp,
                actor,
                "REMOVE_ASSISTANT_PASSKEY",
                format!("ถอนสิทธิ์ Biometrics ผู้ช่วย ({username}): {lbl}"),
            );
        }
    }

    pub fn clear_assistant_passkeys(&mut self, username: &str, timestamp: String) -> usize {
        let mut count = 0usize;
        let mut display = String::new();
        for a in &mut self.admin_auth.assistants {
            if a.username == username {
                count = a.passkeys.len();
                display = a.display_name.clone();
                a.passkeys.clear();
                break;
            }
        }
        if count > 0 {
            self.push_log(
                timestamp,
                "admin",
                "CLEAR_ASSISTANT_PASSKEYS",
                format!("ล้างสิทธิ์ Biometrics ทั้งหมด ({count} อุปกรณ์) ของผู้ช่วย {display} ({username})"),
            );
        }
        count
    }

    pub fn record_assistant_passkey_login(
        &mut self,
        username: &str,
        id: &str,
        timestamp: String,
    ) {
        let mut detail_pair = None;
        for a in &mut self.admin_auth.assistants {
            if a.username == username {
                a.last_login_at = Some(timestamp.clone());
                for p in &mut a.passkeys {
                    if p.id == id {
                        p.last_used_at = Some(timestamp.clone());
                        detail_pair = Some((a.display_name.clone(), p.label.clone()));
                        break;
                    }
                }
                break;
            }
        }
        if let Some((display, dev)) = detail_pair {
            self.push_log(
                timestamp,
                username,
                "LOGIN_ASSISTANT_PASSKEY",
                format!("เข้าสู่ระบบผู้ช่วย ({display}) ด้วย Biometrics: {dev}"),
            );
        }
    }

    pub fn record_assistant_login(&mut self, username: &str, timestamp: String) {
        let mut label = None;
        for a in &mut self.admin_auth.assistants {
            if a.username == username {
                a.last_login_at = Some(timestamp.clone());
                label = Some(format!("{} ({})", a.display_name, a.username));
                break;
            }
        }
        if let Some(lbl) = label {
            self.push_log(
                timestamp,
                username,
                "LOGIN_ASSISTANT",
                format!("เข้าสู่ระบบผู้ช่วยผู้ดูแลระบบ: {lbl}"),
            );
        }
    }
}
