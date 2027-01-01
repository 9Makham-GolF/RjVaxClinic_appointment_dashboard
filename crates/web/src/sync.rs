use data_encoding::BASE64;
use rjvax_core::ClinicState;
use serde::Deserialize;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, Request, RequestInit, RequestMode, Response};

pub const DEFAULT_GH_OWNER: &str = "9Makham-GolF";
pub const DEFAULT_GH_REPO: &str = "RjVaxClinic_appointment_dashboard";

#[derive(Deserialize)]
struct GhFileMeta {
    sha: String,
}

/// Fetch published clinic_state.json from GitHub Pages (read-only, no auth required)
pub async fn fetch_remote_state() -> Option<ClinicState> {
    let win = web_sys::window()?;
    let cache_bust = js_sys::Date::now() as u64;
    let url = format!("./clinic_state.json?t={cache_bust}");
    let resp_val = JsFuture::from(win.fetch_with_str(&url)).await.ok()?;
    let resp: Response = resp_val.dyn_into().ok()?;
    if !resp.ok() {
        return None;
    }
    let text_val = JsFuture::from(resp.text().ok()?).await.ok()?;
    let raw = text_val.as_string()?;
    ClinicState::from_json(&raw).ok()
}

/// Push updated clinic_state.json to GitHub via REST API using Admin's Fine-Grained PAT
pub async fn push_state_to_github(
    token: &str,
    owner: &str,
    repo: &str,
    state: &ClinicState,
) -> Result<(), String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("กรุณากรอก GitHub Personal Access Token ก่อนซิงค์".to_string());
    }
    let win = web_sys::window().ok_or("ไม่พบ window object")?;
    let api_url = format!(
        "https://api.github.com/repos/{}/{}/contents/clinic_state.json",
        owner.trim(),
        repo.trim()
    );

    let headers = Headers::new().map_err(|_| "สร้าง Headers ไม่สำเร็จ")?;
    let _ = headers.set("Accept", "application/vnd.github+json");
    let _ = headers.set("Authorization", &format!("Bearer {token}"));
    let _ = headers.set("Content-Type", "application/json");

    // 1. Get current file SHA
    let get_opts = RequestInit::new();
    get_opts.set_method("GET");
    get_opts.set_mode(RequestMode::Cors);
    get_opts.set_headers(&headers);
    let get_req = Request::new_with_str_and_init(&api_url, &get_opts)
        .map_err(|_| "สร้างคำขอ GET ไม่สำเร็จ")?;
    let get_resp_val = JsFuture::from(win.fetch_with_request(&get_req))
        .await
        .map_err(|_| "เชื่อมต่อ GitHub API ไม่สำเร็จ")?;
    let get_resp: Response = get_resp_val.dyn_into().map_err(|_| "Response ผิดพลาด")?;
    if !get_resp.ok() {
        return Err(format!("ดึงข้อมูลเดิมไม่สำเร็จ (HTTP {})", get_resp.status()));
    }
    let meta_txt = JsFuture::from(get_resp.text().map_err(|_| "อ่านข้อความไม่สำเร็จ")?)
        .await
        .map_err(|_| "อ่านข้อความไม่สำเร็จ")?
        .as_string()
        .ok_or("ข้อมูลว่างเปล่า")?;
    let meta: GhFileMeta =
        serde_json::from_str(&meta_txt).map_err(|_| "แปลงข้อมูล SHA ไม่สำเร็จ")?;

    // 2. PUT updated JSON
    let pretty_json = state.to_json_pretty().map_err(|_| "แปลง JSON ไม่สำเร็จ")?;
    let content_b64 = BASE64.encode(pretty_json.as_bytes());
    let body = serde_json::json!({
        "message": format!("chore(admin): update clinic_state.json ({})", state.updated_at),
        "content": content_b64,
        "sha": meta.sha,
        "branch": "main"
    })
    .to_string();

    let put_opts = RequestInit::new();
    put_opts.set_method("PUT");
    put_opts.set_mode(RequestMode::Cors);
    put_opts.set_headers(&headers);
    put_opts.set_body(&wasm_bindgen::JsValue::from_str(&body));

    let put_req = Request::new_with_str_and_init(&api_url, &put_opts)
        .map_err(|_| "สร้างคำขอ PUT ไม่สำเร็จ")?;
    let put_resp_val = JsFuture::from(win.fetch_with_request(&put_req))
        .await
        .map_err(|_| "อัปโหลดไป GitHub ไม่สำเร็จ")?;
    let put_resp: Response = put_resp_val.dyn_into().map_err(|_| "Response ผิดพลาด")?;
    if !put_resp.ok() {
        return Err(format!(
            "ซิงค์ไม่สำเร็จ (HTTP {} — ตรวจสอบสิทธิ์ Contents: Write ของ Token)",
            put_resp.status()
        ));
    }
    Ok(())
}

/// Trigger GitHub Actions workflow_dispatch on deploy.yml to force-rebuild daily_note.bmp
pub async fn trigger_eink_rebuild_workflow(
    token: &str,
    owner: &str,
    repo: &str,
) -> Result<(), String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("กรุณากรอก GitHub Personal Access Token ในแท็บตั้งค่า (หรือช่องด้านล่าง) ก่อนสั่งอัปเดต".to_string());
    }
    let win = web_sys::window().ok_or("ไม่พบ window object")?;
    let api_url = format!(
        "https://api.github.com/repos/{}/{}/actions/workflows/deploy.yml/dispatches",
        owner.trim(),
        repo.trim()
    );

    let headers = Headers::new().map_err(|_| "สร้าง Headers ไม่สำเร็จ")?;
    let _ = headers.set("Accept", "application/vnd.github+json");
    let _ = headers.set("Authorization", &format!("Bearer {token}"));
    let _ = headers.set("Content-Type", "application/json");

    let body = serde_json::json!({ "ref": "main" }).to_string();

    let opts = RequestInit::new();
    opts.set_method("POST");
    opts.set_mode(RequestMode::Cors);
    opts.set_headers(&headers);
    opts.set_body(&wasm_bindgen::JsValue::from_str(&body));

    let req = Request::new_with_str_and_init(&api_url, &opts)
        .map_err(|_| "สร้างคำขอ POST ไม่สำเร็จ")?;
    let resp_val = JsFuture::from(win.fetch_with_request(&req))
        .await
        .map_err(|_| "เชื่อมต่อ GitHub Actions API ไม่สำเร็จ")?;
    let resp: Response = resp_val.dyn_into().map_err(|_| "Response ผิดพลาด")?;
    // GitHub returns 204 No Content on successful workflow_dispatch
    if resp.status() == 204 || resp.ok() {
        Ok(())
    } else {
        Err(format!(
            "สั่งอัปเดตไม่สำเร็จ (HTTP {} — ตรวจสอบว่า Token มีสิทธิ์ Actions: Read and write)",
            resp.status()
        ))
    }
}
