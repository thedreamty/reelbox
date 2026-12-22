use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use reelbox_core::config::{load_history, save_history};
use reelbox_core::deps;
use reelbox_core::ytdlp::{self, LineEvent};
use reelbox_core::{
    Config, DownloadRequest, HistoryEntry, JobStatus, MediaInfo, Preset, ToolStatus,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

use crate::i18n::tr;
use crate::prefs::show_preferences;
use crate::updater::REPO_URL;
use crate::{runtime, RESOURCE_PREFIX};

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
}

struct AppState {
    config: Rc<RefCell<Config>>,
    ytdlp_status: Rc<RefCell<ToolStatus>>,
    selected_preset: Rc<RefCell<Preset>>,
    preview_info: Rc<RefCell<Option<MediaInfo>>>,
    queue: Rc<RefCell<Vec<QueueItem>>>,
    history: Rc<RefCell<Vec<HistoryEntry>>>,
    next_id: Rc<RefCell<u64>>,
    preset_buttons: Rc<RefCell<Vec<(Preset, gtk4::Button, gtk4::Label)>>>,
}

#[derive(Clone)]
struct UiRefs {
    window: adw::ApplicationWindow,
    toast_overlay: adw::ToastOverlay,
    view_stack: adw::ViewStack,
    ytdlp_banner: adw::Banner,
    prefs_btn: gtk4::Button,
    github_btn: gtk4::Button,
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
    quality_section_label: gtk4::Label,
    preset_grid: gtk4::FlowBox,
    subtitles_check: gtk4::CheckButton,
    embed_thumb_check: gtk4::CheckButton,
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
    PostProcessing {
        id: String,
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

pub fn build_and_present(app: &adw::Application) {
    let builder = gtk4::Builder::from_resource(&format!("{RESOURCE_PREFIX}/ui/window.ui"));
    let window: adw::ApplicationWindow = builder.object("main_window").unwrap();
    window.set_application(Some(app));

    let ui = UiRefs {
        window: window.clone(),
        toast_overlay: builder.object("toast_overlay").unwrap(),
        view_stack: builder.object("view_stack").unwrap(),
        ytdlp_banner: builder.object("ytdlp_banner").unwrap(),
        prefs_btn: builder.object("prefs_btn").unwrap(),
        github_btn: builder.object("github_btn").unwrap(),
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
        quality_section_label: builder.object("quality_section_label").unwrap(),
        preset_grid: builder.object("preset_grid").unwrap(),
        subtitles_check: builder.object("subtitles_check").unwrap(),
        embed_thumb_check: builder.object("embed_thumb_check").unwrap(),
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
        history_summary_label: builder.object("history_summary_label").unwrap(),
        clear_history_btn: builder.object("clear_history_btn").unwrap(),
        clear_history_content: builder.object("clear_history_content").unwrap(),
        history_list_box: builder.object("history_list_box").unwrap(),
    };

    let download_btn: gtk4::Button = builder.object("download_btn").unwrap();

    let cfg = Config::load();
    let initial_preset = cfg.last_preset;
    ui.subtitles_check.set_active(cfg.download_subtitles);
    ui.embed_thumb_check.set_active(cfg.embed_thumbnail);

    let state = AppState {
        config: Rc::new(RefCell::new(cfg)),
        ytdlp_status: Rc::new(RefCell::new(ToolStatus {
            path: None,
            version: None,
            managed: false,
        })),
        selected_preset: Rc::new(RefCell::new(initial_preset)),
        preview_info: Rc::new(RefCell::new(None)),
        queue: Rc::new(RefCell::new(Vec::new())),
        history: Rc::new(RefCell::new(load_history())),
        next_id: Rc::new(RefCell::new(1)),
        preset_buttons: Rc::new(RefCell::new(Vec::new())),
    };

    let (job_tx, job_rx) = async_channel::unbounded::<JobEvent>();

    build_preset_grid(&ui, &state);
    apply_i18n(&ui, &state);
    render_queue(&ui, &state, &job_tx);
    render_history(&ui, &state, &job_tx);

    // Probe yt-dlp on startup
    {
        let custom = state.config.borrow().custom_ytdlp_path.clone();
        let (tx, rx) = async_channel::bounded::<ToolStatus>(1);
        runtime().spawn(async move {
            let st = deps::probe_ytdlp(custom.as_deref()).await;
            let _ = tx.send(st).await;
        });
        let ui = ui.clone();
        let ytdlp_status = state.ytdlp_status.clone();
        glib::spawn_future_local(async move {
            if let Ok(st) = rx.recv().await {
                let missing = !st.is_available();
                *ytdlp_status.borrow_mut() = st;
                ui.ytdlp_banner.set_revealed(missing);
            }
        });
    }

    // Banner button: one-click install yt-dlp
    {
        let ui = ui.clone();
        let ytdlp_status = state.ytdlp_status.clone();
        let banner_widget = ui.ytdlp_banner.clone();
        banner_widget.connect_button_clicked(move |banner| {
            banner.set_title(tr("Downloading yt-dlp…", "Скачивание yt-dlp…"));
            banner.set_button_label(None);
            let (tx, rx) = async_channel::bounded(1);
            runtime().spawn(async move {
                let res = deps::install_or_update_ytdlp().await;
                let _ = tx.send(res).await;
            });
            let ui = ui.clone();
            let ytdlp_status = ytdlp_status.clone();
            glib::spawn_future_local(async move {
                if let Ok(res) = rx.recv().await {
                    match res {
                        Ok(st) => {
                            let ver = st.version.clone().unwrap_or_default();
                            *ytdlp_status.borrow_mut() = st;
                            ui.ytdlp_banner.set_revealed(false);
                            ui.toast_overlay.add_toast(adw::Toast::new(&format!(
                                "{} {ver}",
                                tr("yt-dlp installed:", "yt-dlp установлен:")
                            )));
                        }
                        Err(e) => {
                            ui.ytdlp_banner.set_title(&format!(
                                "{}: {e}",
                                tr("Install failed", "Ошибка установки")
                            ));
                            ui.ytdlp_banner
                                .set_button_label(Some(tr("Retry", "Повторить")));
                        }
                    }
                }
            });
        });
    }

    // GitHub button
    ui.github_btn.connect_clicked(|_| {
        let _ =
            gtk4::gio::AppInfo::launch_default_for_uri(REPO_URL, gtk4::gio::AppLaunchContext::NONE);
    });

    // Preferences button
    {
        let ui_clone = ui.clone();
        let state_clone = state.clone_refs();
        let job_tx_prefs = job_tx.clone();
        ui.prefs_btn.connect_clicked(move |_| {
            let ui_tools = ui_clone.clone();
            let on_tools_changed = Rc::new(move |st: ToolStatus| {
                ui_tools.ytdlp_banner.set_revealed(!st.is_available());
            });
            let ui_lang = ui_clone.clone();
            let state_lang = state_clone.clone_refs();
            let job_tx_lang = job_tx_prefs.clone();
            let on_lang_changed = Rc::new(move || {
                apply_i18n(&ui_lang, &state_lang);
                render_queue(&ui_lang, &state_lang, &job_tx_lang);
                render_history(&ui_lang, &state_lang, &job_tx_lang);
            });
            show_preferences(
                &ui_clone.window,
                state_clone.config.clone(),
                state_clone.ytdlp_status.clone(),
                on_tools_changed,
                on_lang_changed,
            );
        });
    }

    // Paste button
    {
        let url_entry = ui.url_entry.clone();
        let fetch_btn = ui.fetch_btn.clone();
        ui.paste_btn.connect_clicked(move |_| {
            if let Some(display) = gtk4::gdk::Display::default() {
                let clipboard = display.clipboard();
                let url_entry = url_entry.clone();
                let fetch_btn = fetch_btn.clone();
                clipboard.read_text_async(gtk4::gio::Cancellable::NONE, move |res| {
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
                            show_preview(&ui_done, &info);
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

            let req = DownloadRequest {
                url: url.clone(),
                title_hint: title_hint.clone(),
                preset: *state_dl.selected_preset.borrow(),
                output_dir: cfg.download_dir.clone(),
                filename_template: cfg.effective_template(),
                embed_thumbnail: ui_dl.embed_thumb_check.is_active(),
                embed_metadata: cfg.embed_metadata,
                download_subtitles: ui_dl.subtitles_check.is_active(),
                playlist_start,
                playlist_end,
                cookies_from_browser: cfg.cookies_from_browser,
                proxy: cfg.effective_proxy(),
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
            let mut active_widgets: HashMap<String, ()> = HashMap::new();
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
                        let _ = active_widgets.insert(id, ());
                    }
                    JobEvent::PostProcessing { id } => {
                        if let Some(item) =
                            state_ev.queue.borrow_mut().iter_mut().find(|j| j.id == id)
                        {
                            if item.status != JobStatus::Canceled {
                                item.status = JobStatus::Processing;
                                item.fraction = 1.0;
                                item.progress_text = tr("Processing…", "Обработка…").to_string();
                            }
                        }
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
                                    item.status = JobStatus::Failed;
                                    item.error = Some(e.to_string());
                                }
                            }
                        }

                        if let Some(entry) = completed_entry {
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
            selected_preset: self.selected_preset.clone(),
            preview_info: self.preview_info.clone(),
            queue: self.queue.clone(),
            history: self.history.clone(),
            next_id: self.next_id.clone(),
            preset_buttons: self.preset_buttons.clone(),
        }
    }
}

fn preset_icon(preset: Preset) -> &'static str {
    match preset {
        Preset::BestVideo => "video-x-generic-symbolic",
        Preset::Video1080p => "media-playback-start-symbolic",
        Preset::Video720p => "display-brightness-symbolic",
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
    for preset in Preset::ALL {
        let btn = gtk4::Button::new();
        btn.add_css_class("preset-button");
        btn.add_css_class("flat");
        if preset == current {
            btn.add_css_class("preset-active");
        }

        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let icon_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        icon_box.add_css_class("preset-icon-box");
        icon_box.set_halign(gtk4::Align::Center);
        icon_box.set_valign(gtk4::Align::Center);
        let icon = gtk4::Image::from_icon_name(preset_icon(preset));
        icon.set_hexpand(true);
        icon.set_halign(gtk4::Align::Center);
        icon_box.append(&icon);

        let text_col = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        text_col.set_hexpand(true);
        text_col.set_valign(gtk4::Align::Center);

        let title = gtk4::Label::new(Some(preset_title(preset)));
        title.set_halign(gtk4::Align::Start);
        title.add_css_class("preset-title");

        let spec = gtk4::Label::new(Some(preset.badge()));
        spec.set_halign(gtk4::Align::Start);
        spec.add_css_class("preset-spec");

        text_col.append(&title);
        text_col.append(&spec);

        let check = gtk4::Image::from_icon_name("object-select-symbolic");
        check.add_css_class("preset-check");
        check.set_valign(gtk4::Align::Center);

        row.append(&icon_box);
        row.append(&text_col);
        row.append(&check);
        btn.set_child(Some(&row));

        let selected_preset = state.selected_preset.clone();
        let config = state.config.clone();
        let preset_buttons = state.preset_buttons.clone();
        let subtitles_check = ui.subtitles_check.clone();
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
            subtitles_check.set_sensitive(!preset.is_audio());
        });

        ui.preset_grid.insert(&btn, -1);
        buttons.push((preset, btn, title));
    }
    ui.subtitles_check.set_sensitive(!current.is_audio());
}

fn apply_i18n(ui: &UiRefs, state: &AppState) {
    ui.prefs_btn
        .set_tooltip_text(Some(tr("Preferences", "Настройки")));
    ui.github_btn.set_tooltip_text(Some("GitHub"));
    ui.ytdlp_banner
        .set_title(tr("yt-dlp is not installed", "yt-dlp не установлен"));
    ui.ytdlp_banner
        .set_button_label(Some(tr("Install yt-dlp", "Установить yt-dlp")));
    ui.url_entry
        .set_placeholder_text(Some(tr("Paste a link…", "Вставьте ссылку…")));
    ui.paste_btn.set_tooltip_text(Some(tr("Paste", "Вставить")));
    ui.fetch_btn_content.set_label(tr("Preview", "Обзор"));
    ui.fetch_status_label
        .set_label(tr("Loading info…", "Загрузка данных…"));
    ui.playlist_range_label
        .set_label(tr("Playlist range", "Диапазон плейлиста"));
    ui.quality_section_label.set_label(tr("FORMAT", "ФОРМАТ"));
    ui.subtitles_check
        .set_label(Some(tr("Subtitles", "Субтитры")));
    ui.embed_thumb_check
        .set_label(Some(tr("Embed thumbnail", "Встроить обложку")));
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

fn show_preview(ui: &UiRefs, info: &MediaInfo) {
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
        glib::spawn_future_local(async move {
            if let Ok(Some(path)) = rx.recv().await {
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
    // Start oldest queued items first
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
                LineEvent::PostProcessing => {
                    let _ = tx_cb.try_send(JobEvent::PostProcessing { id: id_cb.clone() });
                }
                LineEvent::Destination(path) => {
                    let _ = tx_cb.try_send(JobEvent::Destination {
                        id: id_cb.clone(),
                        path,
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

        // Action buttons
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
            bar.set_fraction(item.fraction.clamp(0.0, 1.0));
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

    let entries = state.history.borrow().clone();
    if entries.is_empty() {
        ui.history_stack.set_visible_child_name("empty");
        return;
    }

    ui.history_stack.set_visible_child_name("list");
    ui.history_summary_label
        .set_label(&format!("{}: {}", tr("Saved", "Сохранено"), entries.len()));

    for entry in entries {
        let row = adw::ActionRow::new();
        row.set_title(&gtk4::glib::markup_escape_text(&entry.title));
        row.set_subtitle(&format!("{} • {}", entry.preset.badge(), entry.url));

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
    let file = gtk4::gio::File::for_path(path);
    let uri = file.uri();
    let _ = gtk4::gio::AppInfo::launch_default_for_uri(&uri, gtk4::gio::AppLaunchContext::NONE);
}
