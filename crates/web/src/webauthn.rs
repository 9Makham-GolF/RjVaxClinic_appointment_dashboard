use js_sys::{Array, Function, Promise, Reflect};
use qrcode::{Color, QrCode};
use serde::{Deserialize, Serialize};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredPasskey {
    pub id: String,
    #[serde(default)]
    pub public_key_spki: String,
    #[serde(default)]
    pub alg: i32,
    #[serde(default)]
    pub device_info: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllowedPasskey {
    pub id: String,
    pub public_key_spki: String,
    pub alg: i32,
}

fn helper_obj() -> Result<JsValue, String> {
    let win = web_sys::window().ok_or("ไม่พบ window object")?;
    let obj = Reflect::get(&win, &JsValue::from_str("RjVaxWebAuthn"))
        .map_err(|_| "ไม่พบโมดูล WebAuthn")?;
    if obj.is_undefined() || obj.is_null() {
        return Err("โมดูล WebAuthn ยังไม่พร้อมใช้งาน กรุณารีเฟรชหน้าเว็บ".to_string());
    }
    Ok(obj)
}

fn extract_js_error(err: JsValue) -> String {
    if let Ok(msg) = Reflect::get(&err, &JsValue::from_str("message")) {
        if let Some(s) = msg.as_string() {
            if !s.is_empty() {
                return s;
            }
        }
    }
    err.as_string()
        .unwrap_or_else(|| "การยืนยันตัวตนด้วย Passkey / Biometrics ไม่สำเร็จหรือถูกยกเลิก".to_string())
}

pub fn is_webauthn_supported() -> bool {
    let Ok(obj) = helper_obj() else {
        return false;
    };
    let Ok(fn_val) = Reflect::get(&obj, &JsValue::from_str("isSupported")) else {
        return false;
    };
    let Ok(func) = fn_val.dyn_into::<Function>() else {
        return false;
    };
    func.call0(&obj)
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub fn generate_random_totp_secret() -> String {
    if let Ok(obj) = helper_obj() {
        if let Ok(fn_val) = Reflect::get(&obj, &JsValue::from_str("randomBase32")) {
            if let Ok(func) = fn_val.dyn_into::<Function>() {
                if let Ok(val) = func.call1(&obj, &JsValue::from_f64(20.0)) {
                    if let Some(secret) = val.as_string() {
                        if secret.len() >= 16 {
                            return secret;
                        }
                    }
                }
            }
        }
    }
    "JBSWY3DPEHPK3PXP".to_string()
}

pub async fn register_admin_passkey(
    username: &str,
    existing_ids: &[String],
) -> Result<RegisteredPasskey, String> {
    register_passkey_for_user(username, "ผู้ดูแลระบบ RJ.VaxClinic", existing_ids).await
}

pub async fn register_passkey_for_user(
    username: &str,
    display_name: &str,
    existing_ids: &[String],
) -> Result<RegisteredPasskey, String> {
    let obj = helper_obj()?;
    let fn_val = Reflect::get(&obj, &JsValue::from_str("registerPasskey"))
        .map_err(|_| "ไม่พบฟังก์ชัน registerPasskey")?;
    let func: Function = fn_val
        .dyn_into()
        .map_err(|_| "ฟังก์ชัน registerPasskey ไม่ถูกต้อง")?;

    let existing_json = serde_json::to_string(existing_ids).unwrap_or_else(|_| "[]".to_string());
    let args = Array::new();
    args.push(&JsValue::from_str("RJ.VaxClinic"));
    args.push(&JsValue::from_str(username));
    args.push(&JsValue::from_str(display_name));
    args.push(&JsValue::from_str(&existing_json));

    let promise_val = func.apply(&obj, &args).map_err(extract_js_error)?;
    let promise: Promise = promise_val
        .dyn_into()
        .map_err(|_| "ไม่สามารถเริ่มลงทะเบียน Passkey ได้")?;

    let cred_val = JsFuture::from(promise).await.map_err(extract_js_error)?;
    let raw = cred_val
        .as_string()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "ไม่ได้รับข้อมูล Passkey จากอุปกรณ์".to_string())?;

    serde_json::from_str::<RegisteredPasskey>(&raw)
        .map_err(|_| "แปลงข้อมูล Public Key ของ Passkey ไม่สำเร็จ".to_string())
}

pub async fn authenticate_admin_passkey(
    allowed_creds: &[AllowedPasskey],
) -> Result<String, String> {
    let obj = helper_obj()?;
    let fn_val = Reflect::get(&obj, &JsValue::from_str("authenticatePasskey"))
        .map_err(|_| "ไม่พบฟังก์ชัน authenticatePasskey")?;
    let func: Function = fn_val
        .dyn_into()
        .map_err(|_| "ฟังก์ชัน authenticatePasskey ไม่ถูกต้อง")?;

    let allowed_json = serde_json::to_string(allowed_creds).unwrap_or_else(|_| "[]".to_string());
    let args = Array::new();
    args.push(&JsValue::from_str(&allowed_json));

    let promise_val = func.apply(&obj, &args).map_err(extract_js_error)?;
    let promise: Promise = promise_val
        .dyn_into()
        .map_err(|_| "ไม่สามารถเริ่มยืนยันตัวตน Passkey ได้")?;

    let matched_val = JsFuture::from(promise).await.map_err(extract_js_error)?;
    matched_val
        .as_string()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "ยืนยันตัวตนด้วย Passkey ไม่สำเร็จ".to_string())
}

pub fn build_totp_uri(username: &str, secret_base32: &str) -> String {
    format!(
        "otpauth://totp/RJ.VaxClinic:{}?secret={}&issuer=RJ.VaxClinic&algorithm=SHA1&digits=6&period=30",
        username.trim(),
        secret_base32.trim()
    )
}

/// Renders a crisp offline SVG QR Code entirely in WASM (secret never leaves browser).
pub fn render_qr_svg(data: &str) -> Option<String> {
    let code = QrCode::new(data.as_bytes()).ok()?;
    let width = code.width();
    let quiet = 4usize;
    let total = width + quiet * 2;
    let mut path = String::with_capacity(width * width * 10);

    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == Color::Dark {
                let px = x + quiet;
                let py = y + quiet;
                path.push_str(&format!("M{px},{py}h1v1h-1z"));
            }
        }
    }

    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total} {total}\" width=\"184\" height=\"184\" shape-rendering=\"crispEdges\"><rect width=\"{total}\" height=\"{total}\" fill=\"#FFFFFF\"/><path d=\"{path}\" fill=\"#0F172A\"/></svg>"
    ))
}
