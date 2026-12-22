mod i18n;
mod prefs;
mod updater;
mod window;

use gtk4::gdk;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use reelbox_core::Config;
use std::sync::OnceLock;

pub const APP_ID: &str = "io.github.thedreamty.Reelbox";
pub const RESOURCE_PREFIX: &str = "/io/github/thedreamty/Reelbox";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to initialize tokio runtime")
    })
}

fn load_resources() {
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/reelbox.gresource"));
    let gbytes = gtk4::glib::Bytes::from_static(bytes);
    let resource = gio::Resource::from_data(&gbytes).expect("failed to load embedded gresource");
    gio::resources_register(&resource);
}

fn load_css() {
    let provider = gtk4::CssProvider::new();
    provider.load_from_resource(&format!("{RESOURCE_PREFIX}/style.css"));
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn register_icon_theme_path() {
    if let Some(display) = gdk::Display::default() {
        let theme = gtk4::IconTheme::for_display(&display);
        theme.add_resource_path(&format!("{RESOURCE_PREFIX}/icons"));
    }
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cfg = Config::load();
    i18n::set_language(cfg.language);

    load_resources();

    let app = adw::Application::builder().application_id(APP_ID).build();

    app.connect_startup(|_| {
        load_css();
        register_icon_theme_path();
    });

    app.connect_activate(|app| {
        if let Some(win) = app.active_window() {
            win.present();
            return;
        }
        window::build_and_present(app);
    });

    app.run();
}
