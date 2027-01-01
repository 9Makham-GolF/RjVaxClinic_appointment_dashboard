use leptos::*;

#[derive(Clone)]
pub struct ConfirmRequest {
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub is_danger: bool,
    pub on_confirm: Callback<()>,
}

#[component]
pub fn ConfirmModal(
    request: ReadSignal<Option<ConfirmRequest>>,
    set_request: WriteSignal<Option<ConfirmRequest>>,
) -> impl IntoView {
    view! {
        {move || request.get().map(|req| {
            let on_ok = req.on_confirm;
            let btn_cls = if req.is_danger { "btn btn-danger" } else { "btn btn-primary" };
            view! {
                <div class="modal-backdrop modal-layer-confirm" on:click=move |_| set_request.set(None)>
                    <div class="modal-card" on:click=move |ev| ev.stop_propagation()>
                        <h2 style="margin: 0 0 8px; font-size: 18px;">{req.title}</h2>
                        <p class="muted" style="margin: 0 0 18px; font-size: 14px; line-height: 1.55;">
                            {req.message}
                        </p>
                        <div style="display: flex; gap: 8px; justify-content: flex-end;">
                            <button
                                type="button"
                                class="btn"
                                on:click=move |_| set_request.set(None)
                            >"ยกเลิก"</button>
                            <button
                                type="button"
                                class=btn_cls
                                on:click=move |_| {
                                    set_request.set(None);
                                    on_ok.call(());
                                }
                            >{req.confirm_label}</button>
                        </div>
                    </div>
                </div>
            }
        })}
    }
}
