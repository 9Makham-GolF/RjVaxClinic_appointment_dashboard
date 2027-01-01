use leptos::*;

/// Secure password/secret input with a press-and-hold eye button:
/// holding pointer down reveals text; releasing or leaving immediately masks it again.
#[component]
pub fn PasswordInput(
    value: ReadSignal<String>,
    on_input: Callback<String>,
    #[prop(into)] placeholder: String,
    #[prop(optional, into)] autocomplete: String,
) -> impl IntoView {
    let (revealed, set_revealed) = create_signal(false);
    let ac = if autocomplete.is_empty() {
        "off".to_string()
    } else {
        autocomplete
    };

    view! {
        <div class="pw-input-wrap">
            <input
                type=move || if revealed.get() { "text" } else { "password" }
                autocomplete=ac
                spellcheck="false"
                autocapitalize="off"
                placeholder=placeholder
                prop:value=value
                on:input=move |ev| on_input.call(event_target_value(&ev))
            />
            <button
                type="button"
                class=move || if revealed.get() { "pw-eye-btn active" } else { "pw-eye-btn" }
                tabindex="-1"
                title="กดค้างเพื่อดูข้อความ ปล่อยเพื่อซ่อน"
                aria-label="กดค้างเพื่อดูข้อความ ปล่อยเพื่อซ่อน"
                on:pointerdown=move |ev| {
                    ev.prevent_default();
                    set_revealed.set(true);
                }
                on:pointerup=move |_| set_revealed.set(false)
                on:pointerleave=move |_| set_revealed.set(false)
                on:pointercancel=move |_| set_revealed.set(false)
                on:blur=move |_| set_revealed.set(false)
                on:contextmenu=move |ev| ev.prevent_default()
            >
                {move || if revealed.get() {
                    view! {
                        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                            <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/>
                            <circle cx="12" cy="12" r="3"/>
                        </svg>
                    }.into_view()
                } else {
                    view! {
                        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                            <path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/>
                            <path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/>
                            <line x1="1" y1="1" x2="23" y2="23"/>
                        </svg>
                    }.into_view()
                }}
            </button>
        </div>
    }
}
