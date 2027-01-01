#![forbid(unsafe_code)]

mod app;
mod components;
mod storage;
mod sync;

use app::App;
use leptos::*;

fn main() {
    mount_to_body(|| view! { <App/> });
}
