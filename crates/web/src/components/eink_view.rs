use crate::storage::{load_gh_token, save_gh_token, touch_admin_session};
use crate::sync::{trigger_eink_rebuild_workflow, DEFAULT_GH_OWNER, DEFAULT_GH_REPO};
use chrono::NaiveDate;
use leptos::*;
use rjvax_core::{format_thai_date, resolve_eink_display_date, ClinicState};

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
pub fn EinkView(
    state: ReadSignal<ClinicState>,
    is_admin: ReadSignal<bool>,
    on_open_admin: Callback<()>,
    on_toast: Callback<String>,
) -> impl IntoView {
    let (cache_bust, set_cache_bust) = create_signal(js_sys::Date::now() as u64);
    let (img_error, set_img_error) = create_signal(false);
    let (gh_token, set_gh_token) = create_signal(load_gh_token());
    let (triggering, set_triggering) = create_signal(false);

    let expected_info = move || {
        let (today, hour) = current_local_date_and_hour();
        let (target, is_next) = resolve_eink_display_date(today, hour, &state.get());
        let tag = if is_next {
            "วันทำการถัดไป (หลัง 15:00 น. หรือวันหยุด)"
        } else {
            "วันทำการวันนี้ (ก่อน 15:00 น.)"
        };
        (format_thai_date(target), target.format("%Y-%m-%d").to_string(), tag)
    };

    let img_src = move || format!("./daily_note.bmp?t={}", cache_bust.get());

    let refresh_preview = move |_| {
        set_img_error.set(false);
        set_cache_bust.set(js_sys::Date::now() as u64);
        on_toast.call("รีเฟรชภาพตัวอย่าง E-Ink ล่าสุดแล้ว".to_string());
    };

    let force_update_eink = move |_| {
        touch_admin_session();
        let token = gh_token.get();
        save_gh_token(&token);
        set_triggering.set(true);
        spawn_local(async move {
            match trigger_eink_rebuild_workflow(&token, DEFAULT_GH_OWNER, DEFAULT_GH_REPO).await {
                Ok(()) => {
                    on_toast.call(
                        "ส่งคำสั่งสร้างภาพ E-Ink ใหม่แล้ว (รอ ~1-2 นาที แล้วกดรีเฟรชภาพตัวอย่าง)".to_string(),
                    );
                }
                Err(e) => on_toast.call(e),
            }
            set_triggering.set(false);
        });
    };

    view! {
        <div class="card">
            <div class="controls-row" style="align-items: center; margin-bottom: 12px;">
                <div>
                    <h2 class="card-title" style="margin: 0 0 2px;">"ภาพที่แสดงบนจอ E-Ink ปัจจุบัน"</h2>
                    <div class="muted">"แสดงไฟล์ daily_note.bmp (400×300, 3 สี) ล่าสุดที่บอร์ด ESP32-S3 ดึงไปแสดง"</div>
                </div>
                <div class="spacer"></div>
                <button class="btn btn-sm" on:click=refresh_preview>
                    "รีเฟรชภาพตัวอย่าง"
                </button>
            </div>

            <div class="eink-stage">
                <div class="eink-bezel">
                    {move || if img_error.get() {
                        view! {
                            <div class="eink-screen" style="display:flex;align-items:center;justify-content:center;padding:24px;text-align:center;color:#64748B;">
                                "ไม่พบไฟล์ daily_note.bmp (อาจยังไม่ได้รัน GitHub Actions หรือกำลังสร้างภาพใหม่)"
                            </div>
                        }.into_view()
                    } else {
                        view! {
                            <img
                                class="eink-screen"
                                src=img_src
                                alt="ภาพตารางวันนัดบนหน้าจอ E-Ink ปัจจุบัน"
                                on:error=move |_| set_img_error.set(true)
                            />
                        }.into_view()
                    }}
                </div>
                <span class="muted">"ขนาดจริง 400 × 300 พิกเซล (Waveshare 4.2 นิ้ว ขาว / ดำ / แดง)"</span>
            </div>

            {move || {
                let (thai_d, iso_d, tag) = expected_info();
                view! {
                    <div class="eink-meta-grid">
                        <div class="eink-meta-box">
                            <div class="eink-meta-label">"วันที่ควรแสดงบนจอ E-Ink ขณะนี้"</div>
                            <div class="eink-meta-value">{thai_d}</div>
                            <div class="date-iso">{iso_d} " • " {tag}</div>
                        </div>
                        <div class="eink-meta-box">
                            <div class="eink-meta-label">"รอบเปลี่ยนภาพอัตโนมัติประจำวัน"</div>
                            <div class="eink-meta-value">"15:00 น. (ทุกวัน)"</div>
                            <div class="date-iso">"GitHub สร้างภาพ 15:00 น. • ESP32-S3 ตื่นดึงภาพ 15:05 น."</div>
                        </div>
                    </div>
                }
            }}
        </div>

        <div class="card">
            <div class="controls-row" style="align-items: center;">
                <div>
                    <h2 class="card-title" style="margin: 0 0 2px;">"บังคับเปลี่ยนหน้าจอ E-Ink (Force Update)"</h2>
                    <div class="muted">
                        "ใช้กรณีที่จอ E-Ink ยังไม่เปลี่ยนเป็นวันทำการปัจจุบัน หรือเพิ่งแก้ไขวันหยุด/วันเปิดเฉพาะกิจ"
                    </div>
                </div>
                <div class="spacer"></div>
                {move || (!is_admin.get()).then(|| view! {
                    <button class="btn btn-soft btn-sm" on:click=move |_| on_open_admin.call(())>
                        "ปลดล็อก Admin เพื่อสั่งเปลี่ยนหน้าจอ"
                    </button>
                })}
            </div>

            {move || is_admin.get().then(|| view! {
                <div style="margin-top: 14px;">
                    <div class="controls-row">
                        <div class="field" style="flex: 1;">
                            <label>"GitHub Fine-Grained PAT (ต้องมีสิทธิ์ Actions: Read and write)"</label>
                            <input
                                type="password"
                                placeholder="github_pat_..."
                                prop:value=gh_token
                                on:input=move |ev| set_gh_token.set(event_target_value(&ev))
                            />
                        </div>
                        <button
                            class="btn btn-primary"
                            disabled=move || triggering.get()
                            on:click=force_update_eink
                        >
                            {move || if triggering.get() { "กำลังส่งคำสั่ง..." } else { "บังคับเปลี่ยนหน้าจอ E-Ink ทันที" }}
                        </button>
                    </div>
                    <p class="muted" style="margin: 10px 0 0;">
                        "หมายเหตุ: หลังกดปุ่ม ระบบบน GitHub จะสร้างภาพ daily_note.bmp ใหม่ภายใน ~1–2 นาที หากบอร์ด ESP32-S3 กำลังอยู่ในโหมด Deep Sleep ให้ยกจอออกจากแท่นแม่เหล็กแล้วประกบกลับเข้าไปใหม่ (หรือกดปุ่ม RST) เพื่อปลุกบอร์ดให้ดึงภาพล่าสุดทันที"
                    </p>
                </div>
            })}
        </div>
    }
}
