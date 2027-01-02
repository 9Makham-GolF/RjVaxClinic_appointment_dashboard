use crate::components::admin_modal::AdminModal;
use crate::components::calculator::CalculatorView;
use crate::components::confirm_modal::{ConfirmModal, ConfirmRequest};
use crate::components::eink_view::EinkView;
use crate::components::holidays_view::HolidaysView;
use crate::components::manual_calc::ManualCalcView;
use crate::components::settings_view::SettingsView;
use crate::storage::{
    load_auth_session, load_state, save_state, set_auth_session, AuthSession,
};
use crate::sync::fetch_remote_state;
use leptos::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Weekly,
    ManualCalc,
    Eink,
    Holidays,
    Settings,
}

#[component]
pub fn App() -> impl IntoView {
    let (active_tab, set_active_tab) = create_signal(ActiveTab::Weekly);
    let (state, set_state) = create_signal(load_state());
    let (auth_session, set_auth_session_sig) = create_signal(load_auth_session());
    let (is_admin, set_is_admin) = create_signal(load_auth_session().is_admin());
    let (admin_modal_open, set_admin_modal_open) = create_signal(false);
    let (confirm_req, set_confirm_req) = create_signal(Option::<ConfirmRequest>::None);
    let (toast_msg, set_toast_msg) = create_signal(Option::<String>::None);

    // Keep `is_admin` ReadSignal synchronized with `auth_session`
    create_effect(move |_| {
        set_is_admin.set(auth_session.get().is_admin());
    });

    let ask_confirm = Callback::new(move |req: ConfirmRequest| {
        set_confirm_req.set(Some(req));
    });

    let sync_from_remote = move || {
        spawn_local(async move {
            if let Some(remote) = fetch_remote_state().await {
                let local_updated = state.get_untracked().updated_at;
                if remote.updated_at > local_updated
                    || (local_updated.is_empty() && !remote.updated_at.is_empty())
                {
                    save_state(&remote);
                    set_state.set(remote);
                }
            }
        });
    };

    // Initial auto-sync on load + periodic 60s background auto-sync across all devices
    create_effect(move |_| {
        sync_from_remote();
        set_interval(
            move || {
                sync_from_remote();
            },
            std::time::Duration::from_secs(60),
        );
    });

    let show_toast = Callback::new(move |msg: String| {
        set_toast_msg.set(Some(msg));
        set_timeout(
            move || set_toast_msg.set(None),
            std::time::Duration::from_millis(2600),
        );
    });

    let logout = move |_| {
        set_auth_session(&AuthSession::None);
        set_auth_session_sig.set(AuthSession::None);
        show_toast.call("ออกจากระบบแล้ว".to_string());
    };

    view! {
        <div class="app-shell">
            <header class="topbar">
                <div class="brand">
                    <img class="brand-logo" src="logo-clinic.png" alt="โลโก้ RJ.VaxClinic โรงพยาบาลราชวิถี" />
                    <div>
                        <h1 class="brand-title">"RJ.VaxClinic - ระบบคำนวณและเกลี่ยวันนัดหมายอัตโนมัติ"</h1>
                        <p class="brand-sub">"คลินิกวัคซีนผู้ใหญ่ครบวงจร โรงพยาบาลราชวิถี • v4.6.1 (Rust)"</p>
                    </div>
                </div>

                <div class="topbar-actions">
                    {move || match auth_session.get() {
                        AuthSession::Admin => view! {
                            <span class="badge badge-admin">"ผู้ดูแลระบบ"</span>
                            <button class="btn btn-sm" on:click=logout>"ออกจากระบบ"</button>
                        }.into_view(),
                        AuthSession::Assistant { display_name, .. } => view! {
                            <span class="badge badge-ok">{format!("ผู้ช่วย: {display_name}")}</span>
                            <button class="btn btn-sm" on:click=logout>"ออกจากระบบ"</button>
                        }.into_view(),
                        AuthSession::None => view! {
                            <button class="btn btn-sm btn-soft" on:click=move |_| set_admin_modal_open.set(true)>
                                "ผู้ดูแลระบบ / ผู้ช่วย"
                            </button>
                        }.into_view(),
                    }}
                </div>
            </header>

            <nav class="tabs">
                <button
                    class=move || if active_tab.get() == ActiveTab::Weekly { "tab-btn active" } else { "tab-btn" }
                    on:click=move |_| set_active_tab.set(ActiveTab::Weekly)
                >
                    "ตารางรายสัปดาห์"
                </button>
                <button
                    class=move || if active_tab.get() == ActiveTab::ManualCalc { "tab-btn active" } else { "tab-btn" }
                    on:click=move |_| set_active_tab.set(ActiveTab::ManualCalc)
                >
                    "คำนวณวันเอง"
                </button>
                <button
                    class=move || if active_tab.get() == ActiveTab::Eink { "tab-btn active" } else { "tab-btn" }
                    on:click=move |_| set_active_tab.set(ActiveTab::Eink)
                >
                    "จอ E-Ink"
                </button>
                <button
                    class=move || if active_tab.get() == ActiveTab::Holidays { "tab-btn active" } else { "tab-btn" }
                    on:click=move |_| set_active_tab.set(ActiveTab::Holidays)
                >
                    "วันหยุด / เปิดเฉพาะกิจ"
                </button>
                <button
                    class=move || if active_tab.get() == ActiveTab::Settings { "tab-btn active" } else { "tab-btn" }
                    on:click=move |_| set_active_tab.set(ActiveTab::Settings)
                >
                    "ตั้งค่า & ความปลอดภัย"
                </button>
            </nav>

            <main>
                {move || match active_tab.get() {
                    ActiveTab::Weekly => view! {
                        <CalculatorView state=state on_toast=show_toast/>
                    }.into_view(),
                    ActiveTab::ManualCalc => view! {
                        <div class="narrow-container">
                            <ManualCalcView state=state />
                        </div>
                    }.into_view(),
                    ActiveTab::Eink => view! {
                        <div class="narrow-container">
                            <EinkView
                                state=state
                                is_admin=is_admin
                                on_open_admin=Callback::new(move |_| set_admin_modal_open.set(true))
                                on_toast=show_toast
                            />
                        </div>
                    }.into_view(),
                    ActiveTab::Holidays => view! {
                        <div class="narrow-container">
                            <HolidaysView
                                state=state
                                set_state=set_state
                                auth_session=auth_session
                                on_open_admin=Callback::new(move |_| set_admin_modal_open.set(true))
                                ask_confirm=ask_confirm
                                on_toast=show_toast
                            />
                        </div>
                    }.into_view(),
                    ActiveTab::Settings => view! {
                        <div class="narrow-container">
                            <SettingsView
                                state=state
                                set_state=set_state
                                is_admin=is_admin
                                auth_session=auth_session
                                ask_confirm=ask_confirm
                                on_toast=show_toast
                            />
                        </div>
                    }.into_view(),
                }}
            </main>

            <footer class="footer">
                "© ธนชาติ ลอไพบูลย์ และธัญวรัตม์ ศิริชาติ • คลินิกวัคซีนผู้ใหญ่ครบวงจร โรงพยาบาลราชวิถี"
            </footer>

            <AdminModal
                open=admin_modal_open
                set_open=set_admin_modal_open
                state=state
                set_state=set_state
                set_auth_session_sig=set_auth_session_sig
                on_toast=show_toast
            />

            <ConfirmModal
                request=confirm_req
                set_request=set_confirm_req
            />

            {move || toast_msg.get().map(|m| view! { <div class="toast">{m}</div> })}
        </div>
    }
}
