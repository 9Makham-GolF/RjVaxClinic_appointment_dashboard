#![forbid(unsafe_code)]

pub mod auth;
pub mod balancer;
pub mod holidays;
pub mod state;

pub use auth::{
    hash_password, validate_password_strength, verify_password, verify_totp_with_step,
    RateLimiter,
};
pub use balancer::{
    add_months_clamped, calculate_appointments, shift_months_clamped, AppointmentItem, BalanceMode,
    IntervalGroup, IntervalSpec, INTERVAL_SPECS,
};
pub use holidays::{
    format_thai_date, format_thai_date_short, format_thai_weekday, get_holiday_name,
    is_closed_day, is_last_working_day_of_week, is_weekend, list_all_holidays_for_year,
    list_holidays_for_year, monday_of_week, next_open_working_day, resolve_eink_display_date,
    resolve_web_default_date, HolidayEntry,
};
pub use state::{
    AdminAuthConfig, AssistantUser, AuditLogEntry, ClinicState, CustomHoliday, HolidayOverride,
    PasskeyCredential,
};
