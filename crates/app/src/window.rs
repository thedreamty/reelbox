use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use reelbox_core::config::{load_history, save_history};
use reelbox_core::deps::{self, InstallEvent};
use reelbox_core::ytdlp::{self, LineEvent};
use reelbox_core::{
    Config, DownloadRequest, HistoryEntry, JobStatus, MediaInfo, Preset, ToolStatus,
};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

use crate::i18n::{self, tr};
use crate::prefs::{show_preferences, PrefsContext};
use crate::updater::{self, SelfUpdateInfo, UpdateStatus, REPO_URL};
use crate::{runtime, APP_ID, RESOURCE_PREFIX, VERSION};

#[derive(Default)]
pub struct UpdateState {
    pub pending_update: Option<SelfUpdateInfo>,
    pub ready_target: Option<PathBuf>,
    pub latest_url: Option<String>,
    pub latest_version: Option<String>,
}

#[derive(Clone)]
struct QueueItem {
    id: String,
    request: DownloadRequest,
    title: String,
    status: JobStatus,
    fraction: f64,
    progress_text: String,
    error: Option<String>,
    output_path: Option<PathBuf>,
    cancel_tx: Option<watch::Sender<bool>>,
    logs: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HistoryFilter {
    All,
    Video,
    Audio,
}

struct AppState {
    config: Rc<RefCell<Config>>,
    ytdlp_status: Rc<RefCell<ToolStatus>>,
    update_state: Rc<RefCell<UpdateState>>,
    selected_preset: Rc<RefCell<Preset>>,
    preview_info: Rc<RefCell<Option<MediaInfo>>>,
    queue: Rc<RefCell<Vec<QueueItem>>>,
    history: Rc<RefCell<Vec<HistoryEntry>>>,
    history_filter: Rc<RefCell<HistoryFilter>>,
    history_query: Rc<RefCell<String>>,
    clipboard_url: Rc<RefCell<Option<String>>>,
    dismissed_clipboard_url: Rc<RefCell<Option<String>>>,
    last_thumb_path: Rc<RefCell<Option<PathBuf>>>,
    ytdlp_install_cancel: Rc<RefCell<Option<tokio::task::AbortHandle>>>,
    next_id: Rc<RefCell<u64>>,
    preset_buttons: Rc<RefCell<Vec<(Preset, gtk4::Button, gtk4::Label)>>>,
}

#[derive(Clone)]
struct UiRefs {
    window: adw::ApplicationWindow,
    toast_overlay: adw::ToastOverlay,
    view_stack: adw::ViewStack,
    check_updates_header_btn: gtk4::Button,
    menu_button: gtk4::MenuButton,
    github_btn: gtk4::Button,
    ytdlp_banner: adw::Banner,
    clipboard_banner: adw::Banner,
    ytdlp_install_card: gtk4::Box,
    ytdlp_install_title: gtk4::Label,
    ytdlp_install_pct: gtk4::Label,
    ytdlp_install_cancel_btn: gtk4::Button,
    ytdlp_install_close_btn: gtk4::Button,
    ytdlp_install_progress: gtk4::ProgressBar,
    ytdlp_log_scroll: gtk4::ScrolledWindow,
    ytdlp_log_view: gtk4::TextView,
    download_page: adw::ViewStackPage,
    url_entry: gtk4::Entry,
    paste_btn: gtk4::Button,
    fetch_btn: gtk4::Button,
    fetch_btn_content: adw::ButtonContent,
    fetch_spinner_row: gtk4::Box,
    fetch_status_label: gtk4::Label,
    preview_card: gtk4::Box,
    preview_thumb: gtk4::Picture,
    preview_title: gtk4::Label,
    preview_uploader: gtk4::Label,
    preview_site_badge: gtk4::Label,
    preview_duration_badge: gtk4::Label,
    preview_playlist_badge: gtk4::Label,
    playlist_range_row: gtk4::Box,
    playlist_range_label: gtk4::Label,
    playlist_start_spin: gtk4::SpinButton,
    playlist_end_spin: gtk4::SpinButton,
    presets_group: adw::PreferencesGroup,
    preset_grid: gtk4::Grid,
    advanced_expander: adw::ExpanderRow,
    quality_row: adw::ComboRow,
    fps_row: adw::ComboRow,
    bitrate_row: adw::SpinRow,
    container_row: adw::ComboRow,
    audio_format_row: adw::ComboRow,
    subtitles_row: adw::SwitchRow,
    subtitle_lang_row: adw::ComboRow,
    subtitles_separate_row: adw::SwitchRow,
    sponsorblock_row: adw::SwitchRow,
    clip_start_row: adw::EntryRow,
    clip_end_row: adw::EntryRow,
    embed_thumb_row: adw::SwitchRow,
    download_btn_content: adw::ButtonContent,
    queue_page: adw::ViewStackPage,
    queue_stack: gtk4::Stack,
    queue_empty_page: adw::StatusPage,
    queue_summary_label: gtk4::Label,
    clear_queue_btn: gtk4::Button,
    clear_queue_content: adw::ButtonContent,
    queue_list_box: gtk4::Box,
    history_page: adw::ViewStackPage,
    history_stack: gtk4::Stack,
    history_empty_page: adw::StatusPage,
    history_search_entry: gtk4::SearchEntry,
    history_filter_all: gtk4::ToggleButton,
    history_filter_video: gtk4::ToggleButton,
    history_filter_audio: gtk4::ToggleButton,
    history_summary_label: gtk4::Label,
    clear_history_btn: gtk4::Button,
    clear_history_content: adw::ButtonContent,
    history_list_box: gtk4::ListBox,
}

enum JobEvent {
    Progress {
        id: String,
        fraction: f64,
        text: String,
    },
    Stage {
        id: String,
        text: String,
    },
    RawLog {
        id: String,
        line: String,
    },
    Destination {
        id: String,
        path: PathBuf,
    },
    Finished {
        id: String,
        result: Result<Option<PathBuf>, reelbox_core::Error>,
    },
}

fn build_primary_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let section = gio::Menu::new();
    section.append(
        Some(tr("_Downloads Folder", "_Папка загрузок")),
        Some("win.open-downloads"),
    );
    section.append(
        Some(tr("_Preferences", "_Настройки")),
        Some("win.preferences"),
    );
    section.append(
        Some(tr("_Check for Updates", "_Проверить обновления")),
        Some("win.check-updates"),
    );
    section.append(
        Some(tr("_About Reelbox", "_О программе")),
        Some("win.about"),
    );
    menu.append_section(None, &section);
    menu
}

fn show_about_dialog(parent: &adw::ApplicationWindow) {
    let about = adw::AboutDialog::builder()
        .application_name("Reelbox")
        .application_icon(APP_ID)
        .version(VERSION)
        .developer_name("Dreamty")
        .license_type(gtk4::License::MitX11)
        .website(REPO_URL)
        .issue_url("https://github.com/thedreamty/reelbox/issues")
        .comments(tr(
            "Download video and audio natively in GNOME using yt-dlp.",
            "Нативная загрузка видео и аудио в GNOME на базе yt-dlp.",
        ))
        .build();
    about.present(Some(parent));
}

pub fn post_toast(
    toast_overlay: &adw::ToastOverlay,
    prefs_dialog: Option<&adw::PreferencesDialog>,
    toast: adw::Toast,
) {
    if let Some(dlg) = prefs_dialog {
        dlg.add_toast(toast);
    } else {
        toast_overlay.add_toast(toast);
    }
}

pub fn sync_prefs_update_button(state: &Rc<RefCell<UpdateState>>, button: &gtk4::Button) {
    let st = state.borrow();
    button.remove_css_class("suggested-action");
    if st.ready_target.is_some() {
        button.set_label(tr("Restart", "Перезапустить"));
        button.add_css_class("suggested-action");
    } else if let Some(ref info) = st.pending_update {
        let lbl = if i18n::is_ru() {
            format!("Обновить {}", info.version)
        } else {
            format!("Update {}", info.version)
        };
        button.set_label(&lbl);
        button.add_css_class("suggested-action");
    } else if st.latest_url.is_some() {
        button.set_label(tr("Open", "Открыть"));
        button.add_css_class("suggested-action");
    } else {
        button.set_label(tr("Check", "Проверить"));
    }
}

pub fn trigger_update_check(
    state: Rc<RefCell<UpdateState>>,
    parent: &adw::ApplicationWindow,
    toast_overlay: &adw::ToastOverlay,
    prefs_dialog: Option<&adw::PreferencesDialog>,
    button: Option<&gtk4::Button>,
    interactive: bool,
) {
    if let Some(btn) = button {
        btn.set_sensitive(false);
        btn.set_label(tr("Checking…", "Проверка…"));
    }

    let (tx, rx) = async_channel::bounded(1);
    runtime().spawn(async move {
        let res = updater::check_for_updates(VERSION).await;
        let _ = tx.send(res).await;
    });

    let parent = parent.clone();
    let toast_overlay = toast_overlay.clone();
    let prefs_weak = prefs_dialog.map(|d| d.downgrade());
    let btn_clone = button.cloned();

    glib::spawn_future_local(async move {
        let received = rx.recv().await;
        if let Some(btn) = &btn_clone {
            btn.set_sensitive(true);
        }
        let prefs_opt = prefs_weak.as_ref().and_then(|w| w.upgrade());

        match received {
            Ok(Ok(UpdateStatus::UpToDate)) => {
                {
                    let mut st = state.borrow_mut();
                    st.pending_update = None;
                    st.latest_url = None;
                    st.latest_version = None;
                }
                if let Some(btn) = &btn_clone {
                    sync_prefs_update_button(&state, btn);
                }
                if interactive {
                    post_toast(
                        &toast_overlay,
                        prefs_opt.as_ref(),
                        adw::Toast::builder()
                            .title(tr("You have the latest version", "У вас последняя версия"))
                            .timeout(4)
                            .build(),
                    );
                }
            }
            Ok(Ok(UpdateStatus::Available {
                version,
                url,
                appimage_url,
                sha256_url,
            })) => {
                let target = updater::detect_appimage_target();
                let self_update = match (target, appimage_url, sha256_url) {
                    (Some(t), Some(a), Some(s)) => Some(SelfUpdateInfo {
                        version: version.clone(),
                        appimage_url: a,
                        sha256_url: s,
                        target: t,
                    }),
                    _ => None,
                };
                {
                    let mut st = state.borrow_mut();
                    st.pending_update = self_update.clone();
                    st.latest_url = Some(url.clone());
                    st.latest_version = Some(version.clone());
                }
                if let Some(btn) = &btn_clone {
                    sync_prefs_update_button(&state, btn);
                }

                let title = if i18n::is_ru() {
                    format!("Доступно обновление {version}")
                } else {
                    format!("Update available: {version}")
                };

                if let Some(info) = self_update {
                    let toast = adw::Toast::builder()
                        .title(title)
                        .button_label(tr("Update", "Обновить"))
                        .timeout(0)
                        .build();
                    let state_c = state.clone();
                    let parent_c = parent.clone();
                    let overlay_c = toast_overlay.clone();
                    let prefs_weak_c = prefs_weak.clone();
                    let btn_c = btn_clone.clone();
                    toast.connect_button_clicked(move |_| {
                        let dlg = prefs_weak_c.as_ref().and_then(|w| w.upgrade());
                        trigger_appimage_update(
                            state_c.clone(),
                            &parent_c,
                            &overlay_c,
                            dlg.as_ref(),
                            btn_c.as_ref(),
                            info.clone(),
                        );
                    });
                    post_toast(&toast_overlay, prefs_opt.as_ref(), toast);
                } else {
                    let toast = adw::Toast::builder()
                        .title(title)
                        .button_label(tr("Open", "Открыть"))
                        .timeout(0)
                        .build();
                    toast.connect_button_clicked(move |_| {
                        let _ =
                            gio::AppInfo::launch_default_for_uri(&url, gio::AppLaunchContext::NONE);
                    });
                    post_toast(&toast_overlay, prefs_opt.as_ref(), toast);
                }
            }
            Ok(Err(err)) => {
                if let Some(btn) = &btn_clone {
                    sync_prefs_update_button(&state, btn);
                }
                if interactive {
                    post_toast(
                        &toast_overlay,
                        prefs_opt.as_ref(),
                        adw::Toast::builder()
                            .title(format!(
                                "{}: {err}",
                                tr("Update check failed", "Ошибка проверки обновлений")
                            ))
                            .timeout(5)
                            .build(),
                    );
                }
            }
            Err(_) => {
                if let Some(btn) = &btn_clone {
                    sync_prefs_update_button(&state, btn);
                }
            }
        }
    });
}

pub fn trigger_appimage_update(
    state: Rc<RefCell<UpdateState>>,
    parent: &adw::ApplicationWindow,
    toast_overlay: &adw::ToastOverlay,
    prefs_dialog: Option<&adw::PreferencesDialog>,
    button: Option<&gtk4::Button>,
    info: SelfUpdateInfo,
) {
    if let Some(btn) = button {
        btn.set_sensitive(false);
        btn.set_label(tr("Downloading…", "Скачивание…"));
    } else {
        post_toast(
            toast_overlay,
            prefs_dialog,
            adw::Toast::builder()
                .title(tr("Downloading update…", "Скачивание обновления…"))
                .timeout(4)
                .build(),
        );
    }

    let (tx, rx) = async_channel::bounded(1);
    let url = info.appimage_url.clone();
    let sha_url = info.sha256_url.clone();
    let target = info.target.clone();
    runtime().spawn(async move {
        let res = updater::install_appimage_update(&url, &sha_url, &target).await;
        let _ = tx.send(res).await;
    });

    let parent = parent.clone();
    let toast_overlay = toast_overlay.clone();
    let prefs_weak = prefs_dialog.map(|d| d.downgrade());
    let btn_clone = button.cloned();
    glib::spawn_future_local(async move {
        let received = rx.recv().await;
        if let Some(btn) = &btn_clone {
            btn.set_sensitive(true);
        }
        let prefs_opt = prefs_weak.as_ref().and_then(|w| w.upgrade());
        match received {
            Ok(Ok(())) => {
                {
                    let mut st = state.borrow_mut();
                    st.pending_update = None;
                    st.ready_target = Some(info.target.clone());
                }
                if let Some(btn) = &btn_clone {
                    sync_prefs_update_button(&state, btn);
                }
                let title = if i18n::is_ru() {
                    format!("Обновлено до {}", info.version)
                } else {
                    format!("Updated to {}", info.version)
                };
                let toast = adw::Toast::builder()
                    .title(title)
                    .button_label(tr("Restart", "Перезапустить"))
                    .timeout(0)
                    .build();
                let target_c = info.target.clone();
                let parent_c = parent.clone();
                let overlay_c = toast_overlay.clone();
                toast.connect_button_clicked(move |_| {
                    if let Err(err) = updater::restart_into(&target_c) {
                        overlay_c.add_toast(adw::Toast::builder().title(err).timeout(5).build());
                    } else if let Some(app) = parent_c.application() {
                        app.quit();
                    }
                });
                post_toast(&toast_overlay, prefs_opt.as_ref(), toast);
            }
            Ok(Err(err)) => {
                if let Some(btn) = &btn_clone {
                    sync_prefs_update_button(&state, btn);
                }
                post_toast(
                    &toast_overlay,
                    prefs_opt.as_ref(),
                    adw::Toast::builder().title(err).timeout(6).build(),
                );
            }
            Err(_) => {
                if let Some(btn) = &btn_clone {
                    sync_prefs_update_button(&state, btn);
                }
            }
        }
    });
}

pub fn build_and_present(app: &adw::Application) {
    let builder = gtk4::Builder::from_resource(&format!("{RESOURCE_PREFIX}/ui/window.ui"));
    let window: adw::ApplicationWindow = builder.object("main_window").unwrap();
    window.set_application(Some(app));

    let ui = UiRefs {
        window: window.clone(),
        toast_overlay: builder.object("toast_overlay").unwrap(),
        view_stack: builder.object("view_stack").unwrap(),
        check_updates_header_btn: builder.object("check_updates_header_btn").unwrap(),
        menu_button: builder.object("menu_button").unwrap(),
        github_btn: builder.object("github_btn").unwrap(),
        ytdlp_banner: builder.object("ytdlp_banner").unwrap(),
        clipboard_banner: builder.object("clipboard_banner").unwrap(),
        ytdlp_install_card: builder.object("ytdlp_install_card").unwrap(),
        ytdlp_install_title: builder.object("ytdlp_install_title").unwrap(),
        ytdlp_install_pct: builder.object("ytdlp_install_pct").unwrap(),
        ytdlp_install_cancel_btn: builder.object("ytdlp_install_cancel_btn").unwrap(),
        ytdlp_install_close_btn: builder.object("ytdlp_install_close_btn").unwrap(),
        ytdlp_install_progress: builder.object("ytdlp_install_progress").unwrap(),
        ytdlp_log_scroll: builder.object("ytdlp_log_scroll").unwrap(),
        ytdlp_log_view: builder.object("ytdlp_log_view").unwrap(),
        download_page: builder.object("download_page").unwrap(),
        url_entry: builder.object("url_entry").unwrap(),
        paste_btn: builder.object("paste_btn").unwrap(),
        fetch_btn: builder.object("fetch_btn").unwrap(),
        fetch_btn_content: builder.object("fetch_btn_content").unwrap(),
        fetch_spinner_row: builder.object("fetch_spinner_row").unwrap(),
        fetch_status_label: builder.object("fetch_status_label").unwrap(),
        preview_card: builder.object("preview_card").unwrap(),
        preview_thumb: builder.object("preview_thumb").unwrap(),
        preview_title: builder.object("preview_title").unwrap(),
        preview_uploader: builder.object("preview_uploader").unwrap(),
        preview_site_badge: builder.object("preview_site_badge").unwrap(),
        preview_duration_badge: builder.object("preview_duration_badge").unwrap(),
        preview_playlist_badge: builder.object("preview_playlist_badge").unwrap(),
        playlist_range_row: builder.object("playlist_range_row").unwrap(),
        playlist_range_label: builder.object("playlist_range_label").unwrap(),
        playlist_start_spin: builder.object("playlist_start_spin").unwrap(),
        playlist_end_spin: builder.object("playlist_end_spin").unwrap(),
        presets_group: builder.object("presets_group").unwrap(),
        preset_grid: builder.object("preset_grid").unwrap(),
        advanced_expander: builder.object("advanced_expander").unwrap(),
        quality_row: builder.object("quality_row").unwrap(),
        fps_row: builder.object("fps_row").unwrap(),
        bitrate_row: builder.object("bitrate_row").unwrap(),
        container_row: builder.object("container_row").unwrap(),
        audio_format_row: builder.object("audio_format_row").unwrap(),
        subtitles_row: builder.object("subtitles_row").unwrap(),
        subtitle_lang_row: builder.object("subtitle_lang_row").unwrap(),
        subtitles_separate_row: builder.object("subtitles_separate_row").unwrap(),
        sponsorblock_row: builder.object("sponsorblock_row").unwrap(),
        clip_start_row: builder.object("clip_start_row").unwrap(),
        clip_end_row: builder.object("clip_end_row").unwrap(),
        embed_thumb_row: builder.object("embed_thumb_row").unwrap(),
        download_btn_content: builder.object("download_btn_content").unwrap(),
        queue_page: builder.object("queue_page").unwrap(),
        queue_stack: builder.object("queue_stack").unwrap(),
        queue_empty_page: builder.object("queue_empty_page").unwrap(),
        queue_summary_label: builder.object("queue_summary_label").unwrap(),
        clear_queue_btn: builder.object("clear_queue_btn").unwrap(),
        clear_queue_content: builder.object("clear_queue_content").unwrap(),
        queue_list_box: builder.object("queue_list_box").unwrap(),
        history_page: builder.object("history_page").unwrap(),
        history_stack: builder.object("history_stack").unwrap(),
        history_empty_page: builder.object("history_empty_page").unwrap(),
        history_search_entry: builder.object("history_search_entry").unwrap(),
        history_filter_all: builder.object("history_filter_all").unwrap(),
        history_filter_video: builder.object("history_filter_video").unwrap(),
        history_filter_audio: builder.object("history_filter_audio").unwrap(),
        history_summary_label: builder.object("history_summary_label").unwrap(),
        clear_history_btn: builder.object("clear_history_btn").unwrap(),
        clear_history_content: builder.object("clear_history_content").unwrap(),
        history_list_box: builder.object("history_list_box").unwrap(),
    };

    let download_btn: gtk4::Button = builder.object("download_btn").unwrap();

    let cfg = Config::load();
    let initial_preset = cfg.last_preset;
    ui.subtitles_row.set_active(cfg.download_subtitles);
    ui.embed_thumb_row.set_active(cfg.embed_thumbnail);

    let state = AppState {
        config: Rc::new(RefCell::new(cfg)),
        ytdlp_status: Rc::new(RefCell::new(ToolStatus {
            path: None,
            version: None,
            managed: false,
        })),
        update_state: Rc::new(RefCell::new(UpdateState::default())),
        selected_preset: Rc::new(RefCell::new(initial_preset)),
        preview_info: Rc::new(RefCell::new(None)),
        queue: Rc::new(RefCell::new(Vec::new())),
        history: Rc::new(RefCell::new(load_history())),
        history_filter: Rc::new(RefCell::new(HistoryFilter::All)),
        history_query: Rc::new(RefCell::new(String::new())),
        clipboard_url: Rc::new(RefCell::new(None)),
        dismissed_clipboard_url: Rc::new(RefCell::new(None)),
        last_thumb_path: Rc::new(RefCell::new(None)),
        ytdlp_install_cancel: Rc::new(RefCell::new(None)),
        next_id: Rc::new(RefCell::new(1)),
        preset_buttons: Rc::new(RefCell::new(Vec::new())),
    };

    let (job_tx, job_rx) = async_channel::unbounded::<JobEvent>();

    // Populate advanced dropdown models
    populate_advanced_models(&ui);
    build_preset_grid(&ui, &state);
    apply_i18n(&ui, &state);
    render_queue(&ui, &state, &job_tx);
    render_history(&ui, &state, &job_tx);

    // Register hamburger menu window actions (matching Periscope)
    {
        let open_dl_action = gio::SimpleAction::new("open-downloads", None);
        let config_dl = state.config.clone();
        open_dl_action.connect_activate(move |_, _| {
            let dir = config_dl.borrow().download_dir.clone();
            open_path(&dir);
        });
        window.add_action(&open_dl_action);

        let prefs_action = gio::SimpleAction::new("preferences", None);
        let ui_clone = ui.clone();
        let state_clone = state.clone_refs();
        let job_tx_prefs = job_tx.clone();
        prefs_action.connect_activate(move |_, _| {
            let ui_tools = ui_clone.clone();
            let on_tools_changed = Rc::new(move |st: ToolStatus| {
                ui_tools.ytdlp_banner.set_revealed(!st.is_available());
            });
            let ui_lang = ui_clone.clone();
            let state_lang = state_clone.clone_refs();
            let job_tx_lang = job_tx_prefs.clone();
            let on_lang_changed = Rc::new(move || {
                populate_advanced_models(&ui_lang);
                apply_i18n(&ui_lang, &state_lang);
                render_queue(&ui_lang, &state_lang, &job_tx_lang);
                render_history(&ui_lang, &state_lang, &job_tx_lang);
            });
            show_preferences(PrefsContext {
                parent: ui_clone.window.clone(),
                toast_overlay: ui_clone.toast_overlay.clone(),
                config: state_clone.config.clone(),
                ytdlp_status: state_clone.ytdlp_status.clone(),
                update_state: state_clone.update_state.clone(),
                on_tools_changed,
                on_lang_changed,
            });
        });
        window.add_action(&prefs_action);

        let check_upd_action = gio::SimpleAction::new("check-updates", None);
        let upd_state_a = state.update_state.clone();
        let win_a = ui.window.clone();
        let ov_a = ui.toast_overlay.clone();
        check_upd_action.connect_activate(move |_, _| {
            trigger_update_check(upd_state_a.clone(), &win_a, &ov_a, None, None, true);
        });
        window.add_action(&check_upd_action);

        let about_action = gio::SimpleAction::new("about", None);
        let win_ab = ui.window.clone();
        about_action.connect_activate(move |_, _| {
            show_about_dialog(&win_ab);
        });
        window.add_action(&about_action);
    }

    // Top-left update check button in header bar (like Periscope)
    {
        let upd_state_h = state.update_state.clone();
        let win_h = ui.window.clone();
        let ov_h = ui.toast_overlay.clone();
        ui.check_updates_header_btn.connect_clicked(move |_| {
            trigger_update_check(upd_state_h.clone(), &win_h, &ov_h, None, None, true);
        });
    }

    // Clean up temporary preview thumbnail when closing window
    {
        let last_thumb = state.last_thumb_path.clone();
        window.connect_close_request(move |_| {
            if let Some(path) = last_thumb.borrow_mut().take() {
                let _ = std::fs::remove_file(path);
            }
            glib::Propagation::Proceed
        });
    }

    // Close and cancel buttons on yt-dlp install log card
    {
        let card = ui.ytdlp_install_card.clone();
        ui.ytdlp_install_close_btn.connect_clicked(move |_| {
            card.set_visible(false);
        });
    }
    {
        let abort_slot = state.ytdlp_install_cancel.clone();
        let ui_cancel = ui.clone();
        ui.ytdlp_install_cancel_btn.connect_clicked(move |btn| {
            if let Some(handle) = abort_slot.borrow_mut().take() {
                handle.abort();
            }
            btn.set_visible(false);
            ui_cancel.ytdlp_install_close_btn.set_visible(true);
            ui_cancel
                .ytdlp_install_title
                .set_label(tr("Canceled", "Отменено"));
            ui_cancel
                .ytdlp_banner
                .set_title(tr("yt-dlp is not installed", "yt-dlp не установлен"));
            ui_cancel
                .ytdlp_banner
                .set_button_label(Some(tr("Install yt-dlp", "Установить yt-dlp")));
            append_log_line(
                &ui_cancel.ytdlp_log_view,
                &ui_cancel.ytdlp_log_scroll,
                tr("Canceled by user.", "Отменено пользователем."),
            );
        });
    }

    // Probe yt-dlp on startup and silently check for yt-dlp updates
    {
        let custom = state.config.borrow().custom_ytdlp_path.clone();
        let (tx, rx) = async_channel::bounded::<(ToolStatus, Option<String>)>(1);
        runtime().spawn(async move {
            let st = deps::probe_ytdlp(custom.as_deref()).await;
            let latest = if st.is_available() && st.managed {
                deps::check_latest_ytdlp_version().await
            } else {
                None
            };
            let _ = tx.send((st, latest)).await;
        });
        let ui = ui.clone();
        let ytdlp_status = state.ytdlp_status.clone();
        glib::spawn_future_local(async move {
            if let Ok((st, latest_opt)) = rx.recv().await {
                let missing = !st.is_available();
                let current_ver = st.version.clone();
                *ytdlp_status.borrow_mut() = st;
                ui.ytdlp_banner.set_revealed(missing);
                if let (Some(cur), Some(latest)) = (current_ver, latest_opt) {
                    if cur != latest && latest > cur {
                        let toast = adw::Toast::builder()
                            .title(format!(
                                "{} {latest}",
                                tr("yt-dlp update available:", "Доступно обновление yt-dlp:")
                            ))
                            .button_label(tr("Update", "Обновить"))
                            .timeout(8)
                            .build();
                        let banner = ui.ytdlp_banner.clone();
                        toast.connect_button_clicked(move |_| {
                            banner.emit_by_name::<()>("button-clicked", &[]);
                        });
                        ui.toast_overlay.add_toast(toast);
                    }
                }
            }
        });
    }

    // Clipboard link auto-detect on startup and window focus
    {
        let check_clipboard = {
            let ui_cb = ui.clone();
            let clip_store = state.clipboard_url.clone();
            let dismissed = state.dismissed_clipboard_url.clone();
            move || {
                if let Some(display) = gtk4::gdk::Display::default() {
                    let cb = display.clipboard();
                    let ui_c = ui_cb.clone();
                    let clip_c = clip_store.clone();
                    let dis_c = dismissed.clone();
                    cb.read_text_async(gio::Cancellable::NONE, move |res| {
                        if let Ok(Some(text)) = res {
                            let trimmed = text.trim();
                            let is_url =
                                trimmed.starts_with("http://") || trimmed.starts_with("https://");
                            let current = ui_c.url_entry.text().to_string();
                            let already_dismissed = dis_c.borrow().as_deref() == Some(trimmed);
                            if is_url && trimmed != current.trim() && !already_dismissed {
                                *clip_c.borrow_mut() = Some(trimmed.to_string());
                                ui_c.clipboard_banner.set_title(&format!(
                                    "{}: {}",
                                    tr("Link in clipboard", "Ссылка в буфере"),
                                    trimmed.chars().take(48).collect::<String>()
                                ));
                                ui_c.clipboard_banner
                                    .set_button_label(Some(tr("Paste", "Вставить")));
                                ui_c.clipboard_banner.set_revealed(true);
                            }
                        }
                    });
                }
            }
        };
        let cc_start = check_clipboard.clone();
        glib::idle_add_local_once(cc_start);
        let focus_ctrl = gtk4::EventControllerFocus::new();
        focus_ctrl.connect_enter(move |_| check_clipboard());
        window.add_controller(focus_ctrl);

        let ui_paste_banner = ui.clone();
        let clip_store = state.clipboard_url.clone();
        let dismissed = state.dismissed_clipboard_url.clone();
        ui.clipboard_banner.connect_button_clicked(move |banner| {
            banner.set_revealed(false);
            if let Some(url) = clip_store.borrow_mut().take() {
                *dismissed.borrow_mut() = Some(url.clone());
                ui_paste_banner.url_entry.set_text(&url);
                ui_paste_banner
                    .view_stack
                    .set_visible_child_name("download");
                ui_paste_banner.fetch_btn.emit_clicked();
            }
        });
    }

    // Drag & Drop URL onto the window
    {
        let drop_target = gtk4::DropTarget::new(String::static_type(), gtk4::gdk::DragAction::COPY);
        let ui_dnd = ui.clone();
        drop_target.connect_drop(move |_, value, _, _| {
            if let Ok(text) = value.get::<String>() {
                let first = text.lines().next().unwrap_or("").trim();
                if first.starts_with("http://") || first.starts_with("https://") {
                    ui_dnd.url_entry.set_text(first);
                    ui_dnd.view_stack.set_visible_child_name("download");
                    ui_dnd.fetch_btn.emit_clicked();
                    return true;
                }
            }
            false
        });
        window.add_controller(drop_target);
    }

    // Silent update check shortly after launch
    {
        let state_upd = state.update_state.clone();
        let window_upd = ui.window.clone();
        let overlay_upd = ui.toast_overlay.clone();
        glib::timeout_add_seconds_local_once(2, move || {
            trigger_update_check(state_upd, &window_upd, &overlay_upd, None, None, false);
        });
    }

    // Banner button: one-click install yt-dlp with live progress bar + logs
    {
        let ui = ui.clone();
        let ytdlp_status = state.ytdlp_status.clone();
        let abort_slot = state.ytdlp_install_cancel.clone();
        let banner_widget = ui.ytdlp_banner.clone();
        banner_widget.connect_button_clicked(move |banner| {
            banner.set_title(tr("Downloading yt-dlp…", "Скачивание yt-dlp…"));
            banner.set_button_label(None);

            ui.ytdlp_install_card.set_visible(true);
            ui.ytdlp_install_cancel_btn.set_visible(true);
            ui.ytdlp_install_close_btn.set_visible(false);
            ui.ytdlp_install_title
                .set_label(tr("Installing yt-dlp…", "Установка yt-dlp…"));
            ui.ytdlp_install_pct.set_label("0%");
            ui.ytdlp_install_progress.set_fraction(0.0);
            ui.ytdlp_log_view.buffer().set_text("");

            enum Msg {
                Ev(InstallEvent),
                Done(reelbox_core::Result<ToolStatus>),
            }

            let (tx, rx) = async_channel::unbounded::<Msg>();
            let handle = runtime().spawn(async move {
                let tx_cb = tx.clone();
                let res = deps::install_or_update_ytdlp_with_progress(move |ev| {
                    let _ = tx_cb.try_send(Msg::Ev(ev));
                })
                .await;
                let _ = tx.send(Msg::Done(res)).await;
            });
            *abort_slot.borrow_mut() = Some(handle.abort_handle());

            let ui = ui.clone();
            let ytdlp_status = ytdlp_status.clone();
            let abort_slot = abort_slot.clone();
            glib::spawn_future_local(async move {
                while let Ok(msg) = rx.recv().await {
                    match msg {
                        Msg::Ev(InstallEvent::Log(line)) => {
                            append_log_line(&ui.ytdlp_log_view, &ui.ytdlp_log_scroll, &line);
                        }
                        Msg::Ev(InstallEvent::Progress { fraction, label }) => {
                            ui.ytdlp_install_progress
                                .set_fraction(fraction.clamp(0.0, 1.0));
                            ui.ytdlp_install_progress.set_text(Some(&label));
                            ui.ytdlp_install_pct
                                .set_label(&format!("{}%", (fraction * 100.0).round() as i32));
                        }
                        Msg::Done(res) => {
                            *abort_slot.borrow_mut() = None;
                            ui.ytdlp_install_cancel_btn.set_visible(false);
                            ui.ytdlp_install_close_btn.set_visible(true);
                            match res {
                                Ok(st) => {
                                    let ver = st.version.clone().unwrap_or_default();
                                    *ytdlp_status.borrow_mut() = st;
                                    ui.ytdlp_banner.set_revealed(false);
                                    ui.ytdlp_install_progress.set_fraction(1.0);
                                    ui.ytdlp_install_pct.set_label("100%");
                                    ui.ytdlp_install_title.set_label(&format!(
                                        "{} {ver}",
                                        tr("yt-dlp installed:", "yt-dlp установлен:")
                                    ));
                                    ui.toast_overlay.add_toast(adw::Toast::new(&format!(
                                        "{} {ver}",
                                        tr("yt-dlp installed:", "yt-dlp установлен:")
                                    )));
                                }
                                Err(e) => {
                                    let err_str = e.to_string();
                                    append_log_line(
                                        &ui.ytdlp_log_view,
                                        &ui.ytdlp_log_scroll,
                                        &format!("ERROR: {err_str}"),
                                    );
                                    ui.ytdlp_install_title
                                        .set_label(tr("Install failed", "Ошибка установки"));
                                    ui.ytdlp_banner.set_title(&format!(
                                        "{}: {err_str}",
                                        tr("Install failed", "Ошибка установки")
                                    ));
                                    ui.ytdlp_banner
                                        .set_button_label(Some(tr("Retry", "Повторить")));
                                }
                            }
                            break;
                        }
                    }
                }
            });
        });
    }

    // GitHub button
    ui.github_btn.connect_clicked(|_| {
        let _ = gio::AppInfo::launch_default_for_uri(REPO_URL, gio::AppLaunchContext::NONE);
    });

    // Paste button
    {
        let url_entry = ui.url_entry.clone();
        let fetch_btn = ui.fetch_btn.clone();
        ui.paste_btn.connect_clicked(move |_| {
            if let Some(display) = gtk4::gdk::Display::default() {
                let clipboard = display.clipboard();
                let url_entry = url_entry.clone();
                let fetch_btn = fetch_btn.clone();
                clipboard.read_text_async(gio::Cancellable::NONE, move |res| {
                    if let Ok(Some(text)) = res {
                        let trimmed = text.trim();
                        if !trimmed.is_empty() {
                            url_entry.set_text(trimmed);
                            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                                fetch_btn.emit_clicked();
                            }
                        }
                    }
                });
            }
        });
    }

    // Fetch / Preview action
    {
        let ui_fetch = ui.clone();
        let state_fetch = state.clone_refs();
        let do_fetch = move || {
            let raw = ui_fetch.url_entry.text().to_string();
            let url = match ytdlp::normalize_url(&raw) {
                Ok(u) => u,
                Err(_) => {
                    ui_fetch.toast_overlay.add_toast(adw::Toast::new(tr(
                        "Enter a valid http:// or https:// link",
                        "Введите корректную ссылку http:// или https://",
                    )));
                    return;
                }
            };
            let Some(bin) = state_fetch.ytdlp_status.borrow().path.clone() else {
                ui_fetch.ytdlp_banner.set_revealed(true);
                ui_fetch.toast_overlay.add_toast(adw::Toast::new(tr(
                    "Install yt-dlp first",
                    "Сначала установите yt-dlp",
                )));
                return;
            };

            ui_fetch.fetch_btn.set_sensitive(false);
            ui_fetch
                .fetch_btn_content
                .set_label(tr("Loading…", "Загрузка…"));
            ui_fetch.fetch_spinner_row.set_visible(true);
            ui_fetch.preview_card.set_visible(false);
            ui_fetch.playlist_range_row.set_visible(false);

            let cfg = state_fetch.config.borrow().clone();
            let cookies = cfg.cookies_from_browser;
            let proxy = cfg.effective_proxy();
            let (tx, rx) = async_channel::bounded(1);
            runtime().spawn(async move {
                let res = ytdlp::fetch_metadata(&bin, &url, cookies, proxy.as_deref()).await;
                let _ = tx.send(res).await;
            });

            let ui_done = ui_fetch.clone();
            let state_done = state_fetch.clone_refs();
            glib::spawn_future_local(async move {
                if let Ok(res) = rx.recv().await {
                    ui_done.fetch_btn.set_sensitive(true);
                    ui_done.fetch_btn_content.set_label(tr("Preview", "Обзор"));
                    ui_done.fetch_spinner_row.set_visible(false);

                    match res {
                        Ok(info) => {
                            show_preview(&ui_done, &state_done, &info);
                            *state_done.preview_info.borrow_mut() = Some(info);
                        }
                        Err(e) => {
                            *state_done.preview_info.borrow_mut() = None;
                            ui_done
                                .toast_overlay
                                .add_toast(adw::Toast::new(&e.to_string()));
                        }
                    }
                }
            });
        };

        let do_fetch_rc = Rc::new(do_fetch);
        let d1 = do_fetch_rc.clone();
        ui.fetch_btn.connect_clicked(move |_| d1());
        let d2 = do_fetch_rc;
        ui.url_entry.connect_activate(move |_| d2());
    }

    // Download button
    {
        let ui_dl = ui.clone();
        let state_dl = state.clone_refs();
        let job_tx_dl = job_tx.clone();
        download_btn.connect_clicked(move |_| {
            let raw = ui_dl.url_entry.text().to_string();
            let url = match ytdlp::normalize_url(&raw) {
                Ok(u) => u,
                Err(_) => {
                    ui_dl.toast_overlay.add_toast(adw::Toast::new(tr(
                        "Enter a valid http:// or https:// link",
                        "Введите корректную ссылку http:// или https://",
                    )));
                    return;
                }
            };
            if !state_dl.ytdlp_status.borrow().is_available() {
                ui_dl.ytdlp_banner.set_revealed(true);
                ui_dl.toast_overlay.add_toast(adw::Toast::new(tr(
                    "Install yt-dlp first",
                    "Сначала установите yt-dlp",
                )));
                return;
            }

            let cfg = state_dl.config.borrow().clone();
            let preview = state_dl.preview_info.borrow().clone();
            let matches_preview = preview.as_ref().is_some_and(|p| p.url == url);
            let title_hint = if matches_preview {
                preview.as_ref().map(|p| p.title.clone())
            } else {
                None
            };
            let is_playlist = matches_preview && preview.as_ref().is_some_and(|p| p.is_playlist);

            let playlist_start = if is_playlist {
                let v = ui_dl.playlist_start_spin.value() as u32;
                (v > 0).then_some(v)
            } else {
                None
            };
            let playlist_end = if is_playlist {
                let v = ui_dl.playlist_end_spin.value() as u32;
                (v > 0).then_some(v)
            } else {
                None
            };

            let max_height = match ui_dl.quality_row.selected() {
                1 => None, // best available explicitly
                2 => Some(2160),
                3 => Some(1440),
                4 => Some(1080),
                5 => Some(720),
                6 => Some(480),
                7 => Some(360),
                _ => None, // from preset
            };
            let max_fps = match ui_dl.fps_row.selected() {
                1 => Some(60),
                2 => Some(30),
                3 => Some(24),
                _ => None,
            };
            let bitrate_val = ui_dl.bitrate_row.value().round() as u32;
            let max_bitrate_mbps = (bitrate_val > 0).then_some(bitrate_val);
            let video_container = match ui_dl.container_row.selected() {
                1 => Some("mp4".to_string()),
                2 => Some("mkv".to_string()),
                3 => Some("webm".to_string()),
                _ => None,
            };
            let audio_format = match ui_dl.audio_format_row.selected() {
                1 => Some("mp3".to_string()),
                2 => Some("opus".to_string()),
                3 => Some("m4a".to_string()),
                4 => Some("flac".to_string()),
                5 => Some("wav".to_string()),
                _ => None,
            };

            let subtitle_lang = match ui_dl.subtitle_lang_row.selected() {
                1 => "ru",
                2 => "en",
                3 => "all",
                _ => "auto",
            }
            .to_string();
            let clip_range = match ytdlp::format_clip_range(
                &ui_dl.clip_start_row.text(),
                &ui_dl.clip_end_row.text(),
            ) {
                Ok(range) => range,
                Err(_) => {
                    ui_dl.toast_overlay.add_toast(adw::Toast::new(tr(
                        "Invalid time format. Use MM:SS or HH:MM:SS.",
                        "Неверный формат времени. Используйте ММ:СС или ЧЧ:ММ:СС.",
                    )));
                    return;
                }
            };

            let req = DownloadRequest {
                url: url.clone(),
                title_hint,
                preset: *state_dl.selected_preset.borrow(),
                output_dir: cfg.download_dir.clone(),
                filename_template: cfg.effective_template(),
                embed_thumbnail: ui_dl.embed_thumb_row.is_active(),
                embed_metadata: cfg.embed_metadata,
                download_subtitles: ui_dl.subtitles_row.is_active(),
                playlist_start,
                playlist_end,
                cookies_from_browser: cfg.cookies_from_browser,
                proxy: cfg.effective_proxy(),
                max_height,
                max_fps,
                max_bitrate_mbps,
                video_container,
                audio_format,
                clip_range,
                sponsorblock_remove: ui_dl.sponsorblock_row.is_active(),
                subtitle_lang,
                subtitles_separate: ui_dl.subtitles_separate_row.is_active(),
            };

            enqueue_download(&ui_dl, &state_dl, &job_tx_dl, req);
            ui_dl.view_stack.set_visible_child_name("queue");
            ui_dl
                .toast_overlay
                .add_toast(adw::Toast::new(tr("Added to queue", "Добавлено в очередь")));
        });
    }

    // Clear finished queue items
    {
        let ui_cq = ui.clone();
        let state_cq = state.clone_refs();
        let job_tx_cq = job_tx.clone();
        ui.clear_queue_btn.connect_clicked(move |_| {
            state_cq.queue.borrow_mut().retain(|item| {
                matches!(
                    item.status,
                    JobStatus::Queued | JobStatus::Downloading | JobStatus::Processing
                )
            });
            render_queue(&ui_cq, &state_cq, &job_tx_cq);
        });
    }

    // History search and filter controls
    {
        let ui_s = ui.clone();
        let state_s = state.clone_refs();
        let tx_s = job_tx.clone();
        ui.history_search_entry
            .connect_search_changed(move |entry| {
                *state_s.history_query.borrow_mut() = entry.text().to_string();
                render_history(&ui_s, &state_s, &tx_s);
            });
    }
    for (btn, mode) in [
        (ui.history_filter_all.clone(), HistoryFilter::All),
        (ui.history_filter_video.clone(), HistoryFilter::Video),
        (ui.history_filter_audio.clone(), HistoryFilter::Audio),
    ] {
        let ui_f = ui.clone();
        let state_f = state.clone_refs();
        let tx_f = job_tx.clone();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                *state_f.history_filter.borrow_mut() = mode;
                render_history(&ui_f, &state_f, &tx_f);
            }
        });
    }

    // Clear history
    {
        let ui_ch = ui.clone();
        let state_ch = state.clone_refs();
        let job_tx_ch = job_tx.clone();
        ui.clear_history_btn.connect_clicked(move |_| {
            state_ch.history.borrow_mut().clear();
            let _ = save_history(&[]);
            render_history(&ui_ch, &state_ch, &job_tx_ch);
        });
    }

    // Listen for job events on the GTK main loop
    {
        let ui_ev = ui.clone();
        let state_ev = state.clone_refs();
        let job_tx_ev = job_tx.clone();
        glib::spawn_future_local(async move {
            while let Ok(ev) = job_rx.recv().await {
                match ev {
                    JobEvent::Progress { id, fraction, text } => {
                        if let Some(item) =
                            state_ev.queue.borrow_mut().iter_mut().find(|j| j.id == id)
                        {
                            if item.status != JobStatus::Canceled {
                                item.status = JobStatus::Downloading;
                                item.fraction = fraction;
                                item.progress_text = text;
                            }
                        }
                    }
                    JobEvent::Stage { id, text } => {
                        if let Some(item) =
                            state_ev.queue.borrow_mut().iter_mut().find(|j| j.id == id)
                        {
                            if item.status != JobStatus::Canceled {
                                let is_post = text.contains("Merging")
                                    || text.contains("Extracting audio")
                                    || text.contains("Remuxing")
                                    || text.contains("Embedding")
                                    || text.contains("metadata");
                                if is_post {
                                    item.status = JobStatus::Processing;
                                    item.fraction = 1.0;
                                }
                                item.progress_text = localize_stage(&text);
                            }
                        }
                    }
                    JobEvent::RawLog { id, line } => {
                        if let Some(item) =
                            state_ev.queue.borrow_mut().iter_mut().find(|j| j.id == id)
                        {
                            item.logs.push(line);
                            if item.logs.len() > 250 {
                                let drain = item.logs.len() - 250;
                                item.logs.drain(0..drain);
                            }
                        }
                        continue;
                    }
                    JobEvent::Destination { id, path } => {
                        if let Some(item) =
                            state_ev.queue.borrow_mut().iter_mut().find(|j| j.id == id)
                        {
                            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                                if !stem.is_empty() {
                                    item.title = stem.to_string();
                                }
                            }
                            item.output_path = Some(path);
                        }
                    }
                    JobEvent::Finished { id, result } => {
                        let mut completed_entry: Option<HistoryEntry> = None;
                        if let Some(item) =
                            state_ev.queue.borrow_mut().iter_mut().find(|j| j.id == id)
                        {
                            item.cancel_tx = None;
                            match result {
                                Ok(path_opt) => {
                                    item.status = JobStatus::Completed;
                                    item.fraction = 1.0;
                                    item.error = None;
                                    if let Some(p) = path_opt {
                                        item.output_path = Some(p);
                                    }
                                    item.progress_text = tr("Completed", "Готово").to_string();
                                    let ts = SystemTime::now()
                                        .duration_since(UNIX_EPOCH)
                                        .map(|d| d.as_secs())
                                        .unwrap_or(0);
                                    completed_entry = Some(HistoryEntry {
                                        id: item.id.clone(),
                                        url: item.request.url.clone(),
                                        title: item.title.clone(),
                                        preset: item.request.preset,
                                        output_path: item.output_path.clone(),
                                        output_dir: item.request.output_dir.clone(),
                                        finished_at_unix: ts,
                                    });
                                }
                                Err(reelbox_core::Error::Canceled) => {
                                    item.status = JobStatus::Canceled;
                                    item.progress_text = tr("Canceled", "Отменено").to_string();
                                }
                                Err(e) => {
                                    let msg = e.to_string();
                                    let display = if msg.contains("403") {
                                        format!(
                                            "{msg}\n{}",
                                            tr(
                                                "Tip: enable Cookies from browser in Preferences.",
                                                "Совет: включите «Cookies из браузера» в Настройках."
                                            )
                                        )
                                    } else {
                                        msg
                                    };
                                    item.status = JobStatus::Failed;
                                    item.error = Some(display);
                                }
                            }
                        }

                        if let Some(entry) = completed_entry {
                            if !ui_ev.window.is_active() {
                                if let Some(app) = ui_ev.window.application() {
                                    let notif = gio::Notification::new(tr(
                                        "Download complete",
                                        "Загрузка завершена",
                                    ));
                                    notif.set_body(Some(&entry.title));
                                    app.send_notification(Some("reelbox-done"), &notif);
                                }
                            }
                            let mut hist = state_ev.history.borrow_mut();
                            hist.insert(0, entry);
                            if hist.len() > 200 {
                                hist.truncate(200);
                            }
                            let _ = save_history(&hist);
                            drop(hist);
                            render_history(&ui_ev, &state_ev, &job_tx_ev);
                        }

                        dispatch_next(&state_ev, &job_tx_ev);
                    }
                }
                render_queue(&ui_ev, &state_ev, &job_tx_ev);
            }
        });
    }

    window.present();
}

impl AppState {
    fn clone_refs(&self) -> Self {
        Self {
            config: self.config.clone(),
            ytdlp_status: self.ytdlp_status.clone(),
            update_state: self.update_state.clone(),
            selected_preset: self.selected_preset.clone(),
            preview_info: self.preview_info.clone(),
            queue: self.queue.clone(),
            history: self.history.clone(),
            history_filter: self.history_filter.clone(),
            history_query: self.history_query.clone(),
            clipboard_url: self.clipboard_url.clone(),
            dismissed_clipboard_url: self.dismissed_clipboard_url.clone(),
            last_thumb_path: self.last_thumb_path.clone(),
            ytdlp_install_cancel: self.ytdlp_install_cancel.clone(),
            next_id: self.next_id.clone(),
            preset_buttons: self.preset_buttons.clone(),
        }
    }
}

fn populate_advanced_models(ui: &UiRefs) {
    let safe_sel = |row: &adw::ComboRow, max_idx: u32| -> u32 {
        let s = row.selected();
        if s == gtk4::INVALID_LIST_POSITION {
            0
        } else {
            s.min(max_idx)
        }
    };

    let q_sel = safe_sel(&ui.quality_row, 7);
    let quality_model = gtk4::StringList::new(&[
        tr("From preset", "Из пресета"),
        tr("Best available", "Максимум"),
        "2160p (4K)",
        "1440p (2K)",
        "1080p",
        "720p",
        "480p",
        "360p",
    ]);
    ui.quality_row.set_model(Some(&quality_model));
    ui.quality_row.set_selected(q_sel);

    let f_sel = safe_sel(&ui.fps_row, 3);
    let fps_model = gtk4::StringList::new(&[tr("Any", "Любой"), "60 fps", "30 fps", "24 fps"]);
    ui.fps_row.set_model(Some(&fps_model));
    ui.fps_row.set_selected(f_sel);

    let c_sel = safe_sel(&ui.container_row, 3);
    let container_model = gtk4::StringList::new(&[tr("Auto", "Авто"), "MP4", "MKV", "WebM"]);
    ui.container_row.set_model(Some(&container_model));
    ui.container_row.set_selected(c_sel);

    let a_sel = safe_sel(&ui.audio_format_row, 5);
    let audio_model = gtk4::StringList::new(&[
        tr("From preset", "Из пресета"),
        "MP3",
        "Opus",
        "M4A",
        "FLAC",
        "WAV",
    ]);
    ui.audio_format_row.set_model(Some(&audio_model));
    ui.audio_format_row.set_selected(a_sel);

    let sl_sel = safe_sel(&ui.subtitle_lang_row, 3);
    let sl_model = gtk4::StringList::new(&[
        tr("Auto (RU/EN)", "Авто (RU/EN)"),
        tr("Russian", "Русский"),
        tr("English", "Английский"),
        tr("All", "Все"),
    ]);
    ui.subtitle_lang_row.set_model(Some(&sl_model));
    ui.subtitle_lang_row.set_selected(sl_sel);
}

fn preset_icon(preset: Preset) -> &'static str {
    match preset {
        Preset::BestVideo => "video-display-symbolic",
        Preset::Video1080p => "video-x-generic-symbolic",
        Preset::Video720p => "emblem-videos-symbolic",
        Preset::Video480p => "applications-multimedia-symbolic",
        Preset::AudioMp3 => "audio-x-generic-symbolic",
        Preset::AudioOpus => "emblem-music-symbolic",
    }
}

fn preset_title(preset: Preset) -> &'static str {
    match preset {
        Preset::BestVideo => tr("Best Video", "Лучшее видео"),
        Preset::Video1080p => "1080p",
        Preset::Video720p => "720p",
        Preset::Video480p => "480p",
        Preset::AudioMp3 => tr("Audio MP3", "Аудио MP3"),
        Preset::AudioOpus => tr("Audio Opus", "Аудио Opus"),
    }
}

fn build_preset_grid(ui: &UiRefs, state: &AppState) {
    let current = *state.selected_preset.borrow();
    let mut buttons = state.preset_buttons.borrow_mut();
    for (idx, &preset) in Preset::ALL.iter().enumerate() {
        let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        content.set_halign(gtk4::Align::Start);
        content.set_valign(gtk4::Align::Center);

        let icon = gtk4::Image::from_icon_name(preset_icon(preset));
        icon.set_pixel_size(16);

        let title = gtk4::Label::new(Some(preset_title(preset)));
        title.set_halign(gtk4::Align::Start);
        title.set_xalign(0.0);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        content.append(&icon);
        content.append(&title);

        let btn = gtk4::Button::builder().child(&content).build();
        btn.set_hexpand(true);
        btn.set_halign(gtk4::Align::Fill);
        btn.add_css_class("preset-button");
        if preset == current {
            btn.add_css_class("preset-active");
        }

        let selected_preset = state.selected_preset.clone();
        let config = state.config.clone();
        let preset_buttons = state.preset_buttons.clone();
        let ui_sync = ui.clone();
        btn.connect_clicked(move |_| {
            *selected_preset.borrow_mut() = preset;
            {
                let mut cfg = config.borrow_mut();
                cfg.last_preset = preset;
                let _ = cfg.save();
            }
            for (p, b, _) in preset_buttons.borrow().iter() {
                if *p == preset {
                    b.add_css_class("preset-active");
                } else {
                    b.remove_css_class("preset-active");
                }
            }
            sync_dependent_rows(&ui_sync, preset);
        });

        let col = (idx % 3) as i32;
        let row = (idx / 3) as i32;
        ui.preset_grid.attach(&btn, col, row, 1, 1);
        buttons.push((preset, btn, title));
    }
    {
        let ui_sub = ui.clone();
        let selected_sub = state.selected_preset.clone();
        ui.subtitles_row.connect_active_notify(move |_| {
            sync_dependent_rows(&ui_sub, *selected_sub.borrow());
        });
    }
    sync_dependent_rows(ui, current);
}

fn sync_dependent_rows(ui: &UiRefs, preset: Preset) {
    let is_video = !preset.is_audio();
    ui.quality_row.set_visible(is_video);
    ui.fps_row.set_visible(is_video);
    ui.bitrate_row.set_visible(is_video);
    ui.container_row.set_visible(is_video);
    ui.subtitles_row.set_visible(is_video);

    let subs_on = is_video && ui.subtitles_row.is_active();
    ui.subtitle_lang_row.set_visible(subs_on);
    ui.subtitles_separate_row.set_visible(subs_on);

    ui.audio_format_row.set_visible(!is_video);
}

fn apply_i18n(ui: &UiRefs, state: &AppState) {
    ui.menu_button.set_menu_model(Some(&build_primary_menu()));
    ui.check_updates_header_btn
        .set_tooltip_text(Some(tr("Check for updates", "Проверить обновления")));
    ui.github_btn.set_tooltip_text(Some("GitHub"));
    ui.ytdlp_banner
        .set_title(tr("yt-dlp is not installed", "yt-dlp не установлен"));
    ui.ytdlp_banner
        .set_button_label(Some(tr("Install yt-dlp", "Установить yt-dlp")));

    ui.download_page.set_title(Some(tr("Download", "Скачать")));
    ui.url_entry
        .set_placeholder_text(Some(tr("Paste a link…", "Вставьте ссылку…")));
    ui.paste_btn.set_tooltip_text(Some(tr("Paste", "Вставить")));
    ui.fetch_btn.set_tooltip_text(Some(tr("Preview", "Обзор")));
    ui.fetch_btn_content.set_label(tr("Preview", "Обзор"));
    ui.fetch_status_label
        .set_label(tr("Loading info…", "Загрузка данных…"));
    ui.playlist_range_label
        .set_label(tr("Playlist range", "Диапазон плейлиста"));
    ui.presets_group.set_title(tr("Presets", "Пресеты"));
    ui.advanced_expander
        .set_title(tr("Advanced options", "Расширенные настройки"));
    ui.quality_row
        .set_title(tr("Max resolution", "Макс. разрешение"));
    ui.fps_row.set_title(tr("Max FPS", "Макс. FPS"));
    ui.bitrate_row
        .set_title(tr("Max bitrate (Mbps)", "Макс. битрейт (Мбит/с)"));
    ui.container_row.set_title(tr("Container", "Контейнер"));
    ui.audio_format_row
        .set_title(tr("Audio format", "Формат аудио"));
    ui.subtitles_row.set_title(tr("Subtitles", "Субтитры"));
    ui.subtitle_lang_row
        .set_title(tr("Subtitle language", "Язык субтитров"));
    ui.subtitles_separate_row.set_title(tr(
        "Save subtitles separately (.srt)",
        "Сохранять субтитры отдельно (.srt)",
    ));
    ui.sponsorblock_row.set_title(tr(
        "SponsorBlock (skip ads/intro)",
        "SponsorBlock (вырезать рекламу/интро)",
    ));
    ui.clip_start_row
        .set_title(tr("Trim start (MM:SS)", "Начало обрезки (ММ:СС)"));
    ui.clip_end_row
        .set_title(tr("Trim end (MM:SS)", "Конец обрезки (ММ:СС)"));
    ui.embed_thumb_row
        .set_title(tr("Embed thumbnail", "Встроить обложку"));
    ui.history_search_entry
        .set_placeholder_text(Some(tr("Search history…", "Поиск по истории…")));
    ui.history_filter_all.set_label(tr("All", "Все"));
    ui.history_filter_video.set_label(tr("Video", "Видео"));
    ui.history_filter_audio.set_label(tr("Audio", "Аудио"));
    ui.download_btn_content.set_label(tr("Download", "Скачать"));

    ui.queue_page.set_title(Some(tr("Queue", "Очередь")));
    ui.queue_empty_page
        .set_title(tr("Queue is empty", "Очередь пуста"));
    ui.queue_empty_page.set_description(Some(tr(
        "Paste a link on the Download tab to start.",
        "Вставьте ссылку на вкладке «Скачать», чтобы начать.",
    )));
    ui.clear_queue_content
        .set_label(tr("Clear finished", "Очистить завершённые"));

    ui.history_page.set_title(Some(tr("History", "История")));
    ui.history_empty_page
        .set_title(tr("No downloads yet", "Загрузок пока нет"));
    ui.history_empty_page.set_description(Some(tr(
        "Completed files will appear here.",
        "Готовые файлы появятся здесь.",
    )));
    ui.clear_history_content
        .set_label(tr("Clear history", "Очистить историю"));

    for (preset, _, label) in state.preset_buttons.borrow().iter() {
        label.set_label(preset_title(*preset));
    }
}

fn append_log_line(view: &gtk4::TextView, scroll: &gtk4::ScrolledWindow, line: &str) {
    let buffer = view.buffer();
    let mut end = buffer.end_iter();
    if buffer.char_count() > 0 {
        buffer.insert(&mut end, "\n");
    }
    buffer.insert(&mut end, line);
    let scroll_clone = scroll.clone();
    glib::idle_add_local_once(move || {
        let a = scroll_clone.vadjustment();
        a.set_value((a.upper() - a.page_size()).max(0.0));
    });
}

fn show_preview(ui: &UiRefs, state: &AppState, info: &MediaInfo) {
    ui.preview_title.set_label(&info.title);
    ui.preview_uploader
        .set_label(info.uploader.as_deref().unwrap_or(""));
    ui.preview_uploader.set_visible(info.uploader.is_some());

    if let Some(ref site) = info.extractor {
        ui.preview_site_badge.set_label(site);
        ui.preview_site_badge.set_visible(true);
    } else {
        ui.preview_site_badge.set_visible(false);
    }

    if let Some(dur) = info.formatted_duration() {
        ui.preview_duration_badge.set_label(&dur);
        ui.preview_duration_badge.set_visible(true);
    } else {
        ui.preview_duration_badge.set_visible(false);
    }

    if info.is_playlist {
        let count_txt = match info.playlist_count {
            Some(n) => format!("{} ({n})", tr("Playlist", "Плейлист")),
            None => tr("Playlist", "Плейлист").to_string(),
        };
        ui.preview_playlist_badge.set_label(&count_txt);
        ui.preview_playlist_badge.set_visible(true);
        ui.playlist_range_row.set_visible(true);
        ui.playlist_start_spin.set_value(0.0);
        ui.playlist_end_spin.set_value(0.0);
    } else {
        ui.preview_playlist_badge.set_visible(false);
        ui.playlist_range_row.set_visible(false);
    }

    ui.preview_thumb.set_filename(None::<&Path>);
    if let Some(old) = state.last_thumb_path.borrow_mut().take() {
        let _ = std::fs::remove_file(old);
    }
    if let Some(thumb_url) = info.thumbnail_url.clone() {
        let tmp_path = std::env::temp_dir().join(format!(
            "reelbox-thumb-{}.img",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let (tx, rx) = async_channel::bounded::<Option<PathBuf>>(1);
        runtime().spawn(async move {
            let res = deps::download_url_to_file(&thumb_url, &tmp_path).await;
            let _ = tx.send(res.ok().map(|_| tmp_path)).await;
        });
        let pic = ui.preview_thumb.clone();
        let last_thumb = state.last_thumb_path.clone();
        glib::spawn_future_local(async move {
            if let Ok(Some(path)) = rx.recv().await {
                *last_thumb.borrow_mut() = Some(path.clone());
                pic.set_filename(Some(&path));
            }
        });
    }

    ui.preview_card.set_visible(true);
}

fn enqueue_download(
    ui: &UiRefs,
    state: &AppState,
    job_tx: &async_channel::Sender<JobEvent>,
    request: DownloadRequest,
) {
    let mut id_num = state.next_id.borrow_mut();
    let id = format!("job-{}", *id_num);
    *id_num += 1;
    drop(id_num);

    let title = request
        .title_hint
        .clone()
        .unwrap_or_else(|| request.url.clone());

    state.queue.borrow_mut().insert(
        0,
        QueueItem {
            id,
            request,
            title,
            status: JobStatus::Queued,
            fraction: 0.0,
            progress_text: tr("Waiting in queue…", "Ожидание в очереди…").to_string(),
            error: None,
            output_path: None,
            cancel_tx: None,
            logs: Vec::new(),
        },
    );

    dispatch_next(state, job_tx);
    render_queue(ui, state, job_tx);
}

fn dispatch_next(state: &AppState, job_tx: &async_channel::Sender<JobEvent>) {
    let Some(ytdlp_bin) = state.ytdlp_status.borrow().path.clone() else {
        return;
    };
    let max_conc = state.config.borrow().max_concurrent.clamp(1, 4) as usize;
    let mut queue = state.queue.borrow_mut();

    let active_count = queue
        .iter()
        .filter(|j| matches!(j.status, JobStatus::Downloading | JobStatus::Processing))
        .count();

    if active_count >= max_conc {
        return;
    }

    let mut available = max_conc - active_count;
    let queued_indices: Vec<usize> = queue
        .iter()
        .enumerate()
        .filter(|(_, j)| j.status == JobStatus::Queued)
        .map(|(i, _)| i)
        .rev()
        .collect();

    for idx in queued_indices {
        if available == 0 {
            break;
        }
        available -= 1;
        let (cancel_tx, cancel_rx) = watch::channel(false);
        let item = &mut queue[idx];
        item.status = JobStatus::Downloading;
        item.progress_text = tr("Starting…", "Запуск…").to_string();
        item.cancel_tx = Some(cancel_tx);

        let id = item.id.clone();
        let req = item.request.clone();
        let tx = job_tx.clone();
        let bin = ytdlp_bin.clone();

        runtime().spawn(async move {
            let id_cb = id.clone();
            let tx_cb = tx.clone();
            let result = ytdlp::run_download(&bin, &req, cancel_rx, move |ev| match ev {
                LineEvent::Progress(p) => {
                    let mut parts = vec![p.percent_text];
                    if let Some(sp) = p.speed {
                        parts.push(sp);
                    }
                    if let Some(eta) = p.eta {
                        parts.push(format!("ETA {eta}"));
                    }
                    let _ = tx_cb.try_send(JobEvent::Progress {
                        id: id_cb.clone(),
                        fraction: p.fraction,
                        text: parts.join(" • "),
                    });
                }
                LineEvent::Stage(text) => {
                    let _ = tx_cb.try_send(JobEvent::Stage {
                        id: id_cb.clone(),
                        text,
                    });
                }
                LineEvent::PostProcessing => {
                    let _ = tx_cb.try_send(JobEvent::Stage {
                        id: id_cb.clone(),
                        text: "Processing…".to_string(),
                    });
                }
                LineEvent::Destination(path) => {
                    let _ = tx_cb.try_send(JobEvent::Destination {
                        id: id_cb.clone(),
                        path,
                    });
                }
                LineEvent::RawLog(line) => {
                    let _ = tx_cb.try_send(JobEvent::RawLog {
                        id: id_cb.clone(),
                        line,
                    });
                }
            })
            .await;

            let _ = tx.send(JobEvent::Finished { id, result }).await;
        });
    }
}

fn render_queue(ui: &UiRefs, state: &AppState, job_tx: &async_channel::Sender<JobEvent>) {
    while let Some(child) = ui.queue_list_box.first_child() {
        ui.queue_list_box.remove(&child);
    }

    let items = state.queue.borrow().clone();
    if items.is_empty() {
        ui.queue_stack.set_visible_child_name("empty");
        ui.queue_page.set_badge_number(0);
        return;
    }

    ui.queue_stack.set_visible_child_name("list");
    let active = items
        .iter()
        .filter(|j| {
            matches!(
                j.status,
                JobStatus::Queued | JobStatus::Downloading | JobStatus::Processing
            )
        })
        .count();
    ui.queue_page.set_badge_number(active as u32);

    ui.queue_summary_label.set_label(&format!(
        "{}: {} ({}: {active})",
        tr("Items", "Задачи"),
        items.len(),
        tr("active", "активно")
    ));

    for item in items {
        let card = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        card.add_css_class("job-card");

        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let badge = gtk4::Label::new(Some(status_label(item.status)));
        badge.add_css_class("status-badge");
        badge.add_css_class(status_css(item.status));

        let title = gtk4::Label::new(Some(&item.title));
        title.set_hexpand(true);
        title.set_halign(gtk4::Align::Start);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title.add_css_class("heading");

        let preset_badge = gtk4::Label::new(Some(item.request.preset.badge()));
        preset_badge.add_css_class("meta-badge");

        top.append(&badge);
        top.append(&title);
        top.append(&preset_badge);

        // Log viewer button on every job card
        {
            let log_btn = gtk4::Button::from_icon_name("utilities-terminal-symbolic");
            log_btn.add_css_class("flat");
            log_btn.set_tooltip_text(Some(tr("Show log", "Показать лог")));
            let win_log = ui.window.clone();
            let job_title = item.title.clone();
            let job_logs = item.logs.clone();
            log_btn.connect_clicked(move |_| {
                show_job_log_dialog(&win_log, &job_title, &job_logs);
            });
            top.append(&log_btn);
        }

        match item.status {
            JobStatus::Queued | JobStatus::Downloading | JobStatus::Processing => {
                let cancel_btn = gtk4::Button::from_icon_name("process-stop-symbolic");
                cancel_btn.add_css_class("flat");
                cancel_btn.set_tooltip_text(Some(tr("Cancel", "Отменить")));
                let id = item.id.clone();
                let queue = state.queue.clone();
                let ui_c = ui.clone();
                let state_c = state.clone_refs();
                let tx_c = job_tx.clone();
                cancel_btn.connect_clicked(move |_| {
                    let mut was_queued = false;
                    if let Some(j) = queue.borrow_mut().iter_mut().find(|x| x.id == id) {
                        if let Some(tx) = j.cancel_tx.take() {
                            let _ = tx.send(true);
                        } else if j.status == JobStatus::Queued {
                            j.status = JobStatus::Canceled;
                            j.progress_text = tr("Canceled", "Отменено").to_string();
                            was_queued = true;
                        }
                    }
                    if was_queued {
                        render_queue(&ui_c, &state_c, &tx_c);
                    }
                });
                top.append(&cancel_btn);
            }
            JobStatus::Completed => {
                let open_btn = gtk4::Button::from_icon_name("folder-open-symbolic");
                open_btn.add_css_class("flat");
                open_btn.set_tooltip_text(Some(tr("Open folder", "Открыть папку")));
                let folder = item
                    .output_path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .unwrap_or(&item.request.output_dir)
                    .to_path_buf();
                open_btn.connect_clicked(move |_| open_path(&folder));
                top.append(&open_btn);
            }
            JobStatus::Failed | JobStatus::Canceled => {
                let retry_btn = gtk4::Button::from_icon_name("view-refresh-symbolic");
                retry_btn.add_css_class("flat");
                retry_btn.set_tooltip_text(Some(tr("Retry", "Повторить")));
                let id = item.id.clone();
                let ui_r = ui.clone();
                let state_r = state.clone_refs();
                let tx_r = job_tx.clone();
                retry_btn.connect_clicked(move |_| {
                    if let Some(j) = state_r.queue.borrow_mut().iter_mut().find(|x| x.id == id) {
                        j.status = JobStatus::Queued;
                        j.fraction = 0.0;
                        j.error = None;
                        j.progress_text =
                            tr("Waiting in queue…", "Ожидание в очереди…").to_string();
                    }
                    dispatch_next(&state_r, &tx_r);
                    render_queue(&ui_r, &state_r, &tx_r);
                });
                top.append(&retry_btn);
            }
        }

        if matches!(
            item.status,
            JobStatus::Completed | JobStatus::Failed | JobStatus::Canceled
        ) {
            let rm_btn = gtk4::Button::from_icon_name("user-trash-symbolic");
            rm_btn.add_css_class("flat");
            rm_btn.set_tooltip_text(Some(tr("Remove", "Убрать")));
            let id = item.id.clone();
            let ui_rm = ui.clone();
            let state_rm = state.clone_refs();
            let tx_rm = job_tx.clone();
            rm_btn.connect_clicked(move |_| {
                state_rm.queue.borrow_mut().retain(|x| x.id != id);
                render_queue(&ui_rm, &state_rm, &tx_rm);
            });
            top.append(&rm_btn);
        }

        card.append(&top);

        if matches!(item.status, JobStatus::Downloading | JobStatus::Processing) {
            let bar = gtk4::ProgressBar::new();
            if item.status == JobStatus::Downloading && item.fraction <= 0.001 {
                bar.set_pulse_step(0.15);
                bar.pulse();
            } else {
                bar.set_fraction(item.fraction.clamp(0.0, 1.0));
            }
            card.append(&bar);
        }

        if let Some(ref err) = item.error {
            let err_lbl = gtk4::Label::new(Some(err));
            err_lbl.set_halign(gtk4::Align::Start);
            err_lbl.set_xalign(0.0);
            err_lbl.set_wrap(true);
            err_lbl.add_css_class("job-error");
            card.append(&err_lbl);
        } else {
            let meta = gtk4::Label::new(Some(&item.progress_text));
            meta.set_halign(gtk4::Align::Start);
            meta.set_xalign(0.0);
            meta.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            meta.add_css_class("job-meta");
            card.append(&meta);
        }

        ui.queue_list_box.append(&card);
    }
}

fn render_history(ui: &UiRefs, state: &AppState, job_tx: &async_channel::Sender<JobEvent>) {
    while let Some(child) = ui.history_list_box.first_child() {
        ui.history_list_box.remove(&child);
    }

    let all_entries = state.history.borrow().clone();
    if all_entries.is_empty() {
        ui.history_stack.set_visible_child_name("empty");
        return;
    }

    ui.history_stack.set_visible_child_name("list");
    let query = state.history_query.borrow().trim().to_lowercase();
    let filter = *state.history_filter.borrow();
    let entries: Vec<HistoryEntry> = all_entries
        .into_iter()
        .filter(|e| match filter {
            HistoryFilter::All => true,
            HistoryFilter::Video => !e.preset.is_audio(),
            HistoryFilter::Audio => e.preset.is_audio(),
        })
        .filter(|e| {
            if query.is_empty() {
                true
            } else {
                e.title.to_lowercase().contains(&query) || e.url.to_lowercase().contains(&query)
            }
        })
        .collect();

    ui.history_summary_label
        .set_label(&format!("{}: {}", tr("Saved", "Сохранено"), entries.len()));

    if entries.is_empty() {
        let empty_row = adw::ActionRow::new();
        empty_row.set_title(tr("Nothing found", "Ничего не найдено"));
        ui.history_list_box.append(&empty_row);
        return;
    }

    for entry in entries {
        let row = adw::ActionRow::new();
        row.set_title(&glib::markup_escape_text(&entry.title));
        row.set_subtitle(&format!("{} • {}", entry.preset.badge(), entry.url));

        if let Some(ref file_path) = entry.output_path {
            if file_path.is_file() {
                let play_btn = gtk4::Button::from_icon_name("media-playback-start-symbolic");
                play_btn.add_css_class("flat");
                play_btn.set_valign(gtk4::Align::Center);
                play_btn.set_tooltip_text(Some(tr("Open file", "Открыть файл")));
                let fp = file_path.clone();
                play_btn.connect_clicked(move |_| open_path(&fp));
                row.add_suffix(&play_btn);
            }
        }

        let copy_btn = gtk4::Button::from_icon_name("edit-copy-symbolic");
        copy_btn.add_css_class("flat");
        copy_btn.set_valign(gtk4::Align::Center);
        copy_btn.set_tooltip_text(Some(tr("Copy link", "Скопировать ссылку")));
        let copy_url = entry.url.clone();
        let overlay_cp = ui.toast_overlay.clone();
        copy_btn.connect_clicked(move |_| {
            if let Some(display) = gtk4::gdk::Display::default() {
                display.clipboard().set_text(&copy_url);
                overlay_cp.add_toast(adw::Toast::new(tr("Link copied", "Ссылка скопирована")));
            }
        });
        row.add_suffix(&copy_btn);

        let open_btn = gtk4::Button::from_icon_name("folder-open-symbolic");
        open_btn.add_css_class("flat");
        open_btn.set_valign(gtk4::Align::Center);
        open_btn.set_tooltip_text(Some(tr("Open folder", "Открыть папку")));
        let target = entry
            .output_path
            .as_ref()
            .and_then(|p| p.parent())
            .unwrap_or(&entry.output_dir)
            .to_path_buf();
        open_btn.connect_clicked(move |_| open_path(&target));
        row.add_suffix(&open_btn);

        let repeat_btn = gtk4::Button::from_icon_name("view-refresh-symbolic");
        repeat_btn.add_css_class("flat");
        repeat_btn.set_valign(gtk4::Align::Center);
        repeat_btn.set_tooltip_text(Some(tr("Download again", "Скачать снова")));
        let ui_rep = ui.clone();
        let state_rep = state.clone_refs();
        let tx_rep = job_tx.clone();
        let entry_rep = entry.clone();
        repeat_btn.connect_clicked(move |_| {
            let cfg = state_rep.config.borrow().clone();
            let req = DownloadRequest {
                url: entry_rep.url.clone(),
                title_hint: Some(entry_rep.title.clone()),
                preset: entry_rep.preset,
                output_dir: cfg.download_dir.clone(),
                filename_template: cfg.effective_template(),
                embed_thumbnail: cfg.embed_thumbnail,
                embed_metadata: cfg.embed_metadata,
                download_subtitles: cfg.download_subtitles,
                playlist_start: None,
                playlist_end: None,
                cookies_from_browser: cfg.cookies_from_browser,
                proxy: cfg.effective_proxy(),
                max_height: None,
                max_fps: None,
                max_bitrate_mbps: None,
                video_container: None,
                audio_format: None,
                clip_range: None,
                sponsorblock_remove: false,
                subtitle_lang: "auto".to_string(),
                subtitles_separate: false,
            };
            enqueue_download(&ui_rep, &state_rep, &tx_rep, req);
            ui_rep.view_stack.set_visible_child_name("queue");
        });
        row.add_suffix(&repeat_btn);

        let del_btn = gtk4::Button::from_icon_name("user-trash-symbolic");
        del_btn.add_css_class("flat");
        del_btn.set_valign(gtk4::Align::Center);
        del_btn.set_tooltip_text(Some(tr("Remove", "Убрать")));
        let del_id = entry.id.clone();
        let del_ts = entry.finished_at_unix;
        let ui_del = ui.clone();
        let state_del = state.clone_refs();
        let tx_del = job_tx.clone();
        del_btn.connect_clicked(move |_| {
            let mut hist = state_del.history.borrow_mut();
            hist.retain(|e| !(e.id == del_id && e.finished_at_unix == del_ts));
            let _ = save_history(&hist);
            drop(hist);
            render_history(&ui_del, &state_del, &tx_del);
        });
        row.add_suffix(&del_btn);

        ui.history_list_box.append(&row);
    }
}

fn show_job_log_dialog(parent: &adw::ApplicationWindow, title: &str, logs: &[String]) {
    let dialog = adw::Dialog::builder()
        .title(title)
        .content_width(600)
        .content_height(380)
        .build();

    let toolbar_view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let copy_btn = gtk4::Button::from_icon_name("edit-copy-symbolic");
    copy_btn.set_tooltip_text(Some(tr("Copy log", "Скопировать лог")));
    let full_text = if logs.is_empty() {
        tr("No log output yet.", "Лог пока пуст.").to_string()
    } else {
        logs.join("\n")
    };
    let copy_text = full_text.clone();
    copy_btn.connect_clicked(move |_| {
        if let Some(display) = gtk4::gdk::Display::default() {
            display.clipboard().set_text(&copy_text);
        }
    });
    header.pack_end(&copy_btn);
    toolbar_view.add_top_bar(&header);

    let scroll = gtk4::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(12)
        .margin_end(12)
        .build();
    let view = gtk4::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .build();
    view.add_css_class("log-view");
    view.buffer().set_text(&full_text);
    scroll.set_child(Some(&view));
    toolbar_view.set_content(Some(&scroll));
    dialog.set_child(Some(&toolbar_view));
    dialog.present(Some(parent));
}

fn localize_stage(stage: &str) -> String {
    match stage {
        "Merging audio & video…" => {
            tr("Merging audio & video…", "Склейка видео и аудио…").to_string()
        }
        "Extracting audio…" => tr("Extracting audio…", "Извлечение аудио…").to_string(),
        "Remuxing container…" => {
            tr("Remuxing container…", "Переупаковка контейнера…").to_string()
        }
        "Embedding thumbnail…" => tr("Embedding thumbnail…", "Встраивание обложки…").to_string(),
        "Writing metadata…" => tr("Writing metadata…", "Запись метаданных…").to_string(),
        "Embedding subtitles…" => {
            tr("Embedding subtitles…", "Встраивание субтитров…").to_string()
        }
        "Opening link…" => tr("Opening link…", "Открытие ссылки…").to_string(),
        "Loading page…" => tr("Loading page…", "Загрузка страницы…").to_string(),
        "Solving site challenge…" => {
            tr("Solving site challenge…", "Обход проверки сайта…").to_string()
        }
        "Preparing download…" => tr("Preparing download…", "Подготовка загрузки…").to_string(),
        "Starting file transfer…" => {
            tr("Starting file transfer…", "Начало загрузки файла…").to_string()
        }
        "Fetching stream info…" => {
            tr("Fetching stream info…", "Получение данных о потоке…").to_string()
        }
        "Processing…" => tr("Processing…", "Обработка…").to_string(),
        other => other.to_string(),
    }
}

fn status_label(status: JobStatus) -> &'static str {
    match status {
        JobStatus::Queued => tr("Queued", "В очереди"),
        JobStatus::Downloading => tr("Downloading", "Скачивание"),
        JobStatus::Processing => tr("Processing", "Обработка"),
        JobStatus::Completed => tr("Done", "Готово"),
        JobStatus::Failed => tr("Failed", "Ошибка"),
        JobStatus::Canceled => tr("Canceled", "Отменено"),
    }
}

fn status_css(status: JobStatus) -> &'static str {
    match status {
        JobStatus::Queued => "status-queued",
        JobStatus::Downloading | JobStatus::Processing => "status-active",
        JobStatus::Completed => "status-done",
        JobStatus::Failed | JobStatus::Canceled => "status-error",
    }
}

fn open_path(path: &Path) {
    let file = gio::File::for_path(path);
    let uri = file.uri();
    let _ = gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE);
}
