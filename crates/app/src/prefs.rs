use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use reelbox_core::config::TEMPLATE_PRESETS;
use reelbox_core::deps::{self, InstallEvent};
use reelbox_core::{BrowserCookies, Config, Language, ToolStatus};
use std::cell::RefCell;
use std::rc::Rc;

use crate::i18n::{set_language, tr};
use crate::window::{
    post_toast, sync_prefs_update_button, trigger_appimage_update, trigger_update_check,
    UpdateState,
};
use crate::{runtime, RESOURCE_PREFIX, VERSION};

pub struct PrefsContext {
    pub parent: adw::ApplicationWindow,
    pub toast_overlay: adw::ToastOverlay,
    pub config: Rc<RefCell<Config>>,
    pub ytdlp_status: Rc<RefCell<ToolStatus>>,
    pub update_state: Rc<RefCell<UpdateState>>,
    pub on_tools_changed: Rc<dyn Fn(ToolStatus)>,
    pub on_lang_changed: Rc<dyn Fn()>,
}

pub fn show_preferences(ctx: PrefsContext) {
    let builder =
        gtk4::Builder::from_resource(&format!("{RESOURCE_PREFIX}/ui/preferences_dialog.ui"));

    let dialog: adw::PreferencesDialog = builder.object("preferences_dialog").unwrap();
    let general_page: adw::PreferencesPage = builder.object("general_page").unwrap();
    let general_group: adw::PreferencesGroup = builder.object("general_group").unwrap();
    let language_row: adw::ComboRow = builder.object("language_row").unwrap();
    let updates_row: adw::ActionRow = builder.object("updates_row").unwrap();
    let check_updates_button: gtk4::Button = builder.object("check_updates_button").unwrap();
    let downloads_group: adw::PreferencesGroup = builder.object("downloads_group").unwrap();
    let download_dir_row: adw::ActionRow = builder.object("download_dir_row").unwrap();
    let choose_dir_btn: gtk4::Button = builder.object("choose_dir_btn").unwrap();
    let choose_dir_content: adw::ButtonContent = builder.object("choose_dir_content").unwrap();
    let template_row: adw::ComboRow = builder.object("template_row").unwrap();
    let custom_template_row: adw::EntryRow = builder.object("custom_template_row").unwrap();
    let concurrent_row: adw::SpinRow = builder.object("concurrent_row").unwrap();
    let default_metadata_row: adw::SwitchRow = builder.object("default_metadata_row").unwrap();
    let default_thumb_row: adw::SwitchRow = builder.object("default_thumb_row").unwrap();
    let default_subs_row: adw::SwitchRow = builder.object("default_subs_row").unwrap();
    let tools_group: adw::PreferencesGroup = builder.object("tools_group").unwrap();
    let ytdlp_row: adw::ActionRow = builder.object("ytdlp_row").unwrap();
    let ytdlp_action_btn: gtk4::Button = builder.object("ytdlp_action_btn").unwrap();
    let ytdlp_action_content: adw::ButtonContent = builder.object("ytdlp_action_content").unwrap();
    let ytdlp_progress_row: adw::ActionRow = builder.object("ytdlp_progress_row").unwrap();
    let ytdlp_pct_label: gtk4::Label = builder.object("ytdlp_pct_label").unwrap();
    let ytdlp_log_expander: adw::ExpanderRow = builder.object("ytdlp_log_expander").unwrap();
    let ytdlp_prefs_log_view: gtk4::TextView = builder.object("ytdlp_prefs_log_view").unwrap();
    let ytdlp_prefs_log_scroll: gtk4::ScrolledWindow =
        builder.object("ytdlp_prefs_log_scroll").unwrap();
    let ffmpeg_row: adw::ActionRow = builder.object("ffmpeg_row").unwrap();
    let network_group: adw::PreferencesGroup = builder.object("network_group").unwrap();
    let cookies_row: adw::ComboRow = builder.object("cookies_row").unwrap();
    let proxy_row: adw::EntryRow = builder.object("proxy_row").unwrap();

    // Populate models
    let lang_model = gtk4::StringList::new(&[tr("Auto", "Авто"), "English", "Русский"]);
    language_row.set_model(Some(&lang_model));

    let template_labels = [
        "%(title)s [%(id)s].%(ext)s",
        "%(title)s.%(ext)s",
        "%(uploader)s - %(title)s.%(ext)s",
        "%(playlist_index)02d - %(title)s.%(ext)s",
        tr("Custom", "Свой шаблон"),
    ];
    let template_model = gtk4::StringList::new(&template_labels);
    template_row.set_model(Some(&template_model));

    let cookie_labels: Vec<String> = BrowserCookies::ALL
        .iter()
        .map(|c| {
            if *c == BrowserCookies::None {
                tr("None", "Нет").to_string()
            } else {
                c.label().to_string()
            }
        })
        .collect();
    let cookie_refs: Vec<&str> = cookie_labels.iter().map(String::as_str).collect();
    let cookies_model = gtk4::StringList::new(&cookie_refs);
    cookies_row.set_model(Some(&cookies_model));

    // Apply localization
    let apply_labels = {
        let dialog = dialog.clone();
        let general_page = general_page.clone();
        let general_group = general_group.clone();
        let language_row = language_row.clone();
        let updates_row = updates_row.clone();
        let downloads_group = downloads_group.clone();
        let download_dir_row = download_dir_row.clone();
        let choose_dir_content = choose_dir_content.clone();
        let template_row = template_row.clone();
        let custom_template_row = custom_template_row.clone();
        let concurrent_row = concurrent_row.clone();
        let default_metadata_row = default_metadata_row.clone();
        let default_thumb_row = default_thumb_row.clone();
        let default_subs_row = default_subs_row.clone();
        let tools_group = tools_group.clone();
        let ytdlp_progress_row = ytdlp_progress_row.clone();
        let ytdlp_log_expander = ytdlp_log_expander.clone();
        let network_group = network_group.clone();
        let cookies_row = cookies_row.clone();
        let proxy_row = proxy_row.clone();
        let check_updates_button = check_updates_button.clone();
        let update_state = ctx.update_state.clone();
        move || {
            dialog.set_title(tr("Preferences", "Настройки"));
            general_page.set_title(tr("General", "Общие"));
            general_group.set_title(tr("General", "Общие"));
            language_row.set_title(tr("Language", "Язык"));
            updates_row.set_title(tr("Updates", "Обновления"));
            updates_row.set_subtitle(&format!("{} {VERSION}", tr("Version", "Версия")));
            sync_prefs_update_button(&update_state, &check_updates_button);
            downloads_group.set_title(tr("Downloads", "Загрузки"));
            download_dir_row.set_title(tr("Download folder", "Папка загрузок"));
            choose_dir_content.set_label(tr("Choose", "Выбрать"));
            template_row.set_title(tr("Filename template", "Шаблон имени файла"));
            custom_template_row.set_title(tr("Custom template", "Свой шаблон"));
            concurrent_row.set_title(tr("Simultaneous downloads", "Одновременных загрузок"));
            default_metadata_row.set_title(tr("Embed metadata", "Встраивать метаданные"));
            default_thumb_row.set_title(tr("Embed thumbnail", "Встраивать обложку"));
            default_subs_row.set_title(tr("Download subtitles", "Скачивать субтитры"));
            tools_group.set_title(tr("Tools", "Инструменты"));
            ytdlp_progress_row.set_title(tr("Progress", "Прогресс"));
            ytdlp_log_expander.set_title(tr("Install log", "Лог установки"));
            network_group.set_title(tr("Cookies & Proxy", "Cookies и прокси"));
            cookies_row.set_title(tr("Cookies from browser", "Cookies из браузера"));
            proxy_row.set_title(tr("Proxy", "Прокси"));
        }
    };
    apply_labels();

    // Initialize values from config
    {
        let cfg = ctx.config.borrow();
        let lang_idx = match cfg.language {
            Language::Auto => 0,
            Language::En => 1,
            Language::Ru => 2,
        };
        language_row.set_selected(lang_idx);
        download_dir_row.set_subtitle(&cfg.download_dir.to_string_lossy());

        let tpl = cfg.effective_template();
        if let Some(pos) = TEMPLATE_PRESETS.iter().position(|p| *p == tpl) {
            template_row.set_selected(pos as u32);
            custom_template_row.set_visible(false);
        } else {
            template_row.set_selected(TEMPLATE_PRESETS.len() as u32);
            custom_template_row.set_visible(true);
        }
        custom_template_row.set_text(&tpl);

        concurrent_row.set_value(cfg.max_concurrent.clamp(1, 4) as f64);
        default_metadata_row.set_active(cfg.embed_metadata);
        default_thumb_row.set_active(cfg.embed_thumbnail);
        default_subs_row.set_active(cfg.download_subtitles);

        let cookie_idx = BrowserCookies::ALL
            .iter()
            .position(|c| *c == cfg.cookies_from_browser)
            .unwrap_or(0);
        cookies_row.set_selected(cookie_idx as u32);
        proxy_row.set_text(&cfg.proxy);
    }

    // Tool status helper
    let render_ytdlp_row = {
        let ytdlp_row = ytdlp_row.clone();
        let ytdlp_action_content = ytdlp_action_content.clone();
        move |st: &ToolStatus| {
            if let Some(ref ver) = st.version {
                let src = if st.managed {
                    tr("managed", "встроенный")
                } else {
                    tr("system", "системный")
                };
                ytdlp_row.set_subtitle(&format!("{ver} ({src})"));
                ytdlp_action_content.set_label(tr("Update", "Обновить"));
                ytdlp_action_content.set_icon_name("view-refresh-symbolic");
            } else {
                ytdlp_row.set_subtitle(tr("Not installed", "Не установлен"));
                ytdlp_action_content.set_label(tr("Install", "Установить"));
                ytdlp_action_content.set_icon_name("folder-download-symbolic");
            }
        }
    };
    render_ytdlp_row(&ctx.ytdlp_status.borrow());

    // Probe ffmpeg
    {
        let (tx, rx) = async_channel::bounded::<ToolStatus>(1);
        runtime().spawn(async move {
            let st = deps::probe_ffmpeg().await;
            let _ = tx.send(st).await;
        });
        let ffmpeg_row = ffmpeg_row.clone();
        glib::spawn_future_local(async move {
            if let Ok(st) = rx.recv().await {
                if let Some(ver) = st.version {
                    ffmpeg_row.set_subtitle(&ver);
                } else {
                    ffmpeg_row.set_subtitle(tr(
                        "Not found (optional, needed for merging/MP3)",
                        "Не найден (нужен для склейки и MP3)",
                    ));
                }
            }
        });
    }

    // Language change
    {
        let config = ctx.config.clone();
        let apply_labels = apply_labels.clone();
        let on_lang_changed = ctx.on_lang_changed.clone();
        let render_ytdlp_row = render_ytdlp_row.clone();
        let ytdlp_status = ctx.ytdlp_status.clone();
        language_row.connect_selected_notify(move |row| {
            let lang = match row.selected() {
                1 => Language::En,
                2 => Language::Ru,
                _ => Language::Auto,
            };
            {
                let mut cfg = config.borrow_mut();
                cfg.language = lang;
                let _ = cfg.save();
            }
            set_language(lang);
            apply_labels();
            render_ytdlp_row(&ytdlp_status.borrow());
            on_lang_changed();
        });
    }

    // Periscope-style AppImage updater button
    {
        let parent = ctx.parent.clone();
        let toast_overlay = ctx.toast_overlay.clone();
        let update_state = ctx.update_state.clone();
        let dialog_weak = dialog.downgrade();
        check_updates_button.connect_clicked(move |btn| {
            let prefs_dlg = dialog_weak.upgrade();
            let (ready_target, pending_update) = {
                let st = update_state.borrow();
                (st.ready_target.clone(), st.pending_update.clone())
            };
            if let Some(target) = ready_target {
                if let Err(err) = crate::updater::restart_into(&target) {
                    post_toast(
                        &toast_overlay,
                        prefs_dlg.as_ref(),
                        adw::Toast::builder().title(err).timeout(5).build(),
                    );
                } else if let Some(app) = parent.application() {
                    app.quit();
                }
                return;
            }
            if let Some(info) = pending_update {
                trigger_appimage_update(
                    update_state.clone(),
                    &parent,
                    &toast_overlay,
                    prefs_dlg.as_ref(),
                    Some(btn),
                    info,
                );
                return;
            }
            trigger_update_check(
                update_state.clone(),
                &parent,
                &toast_overlay,
                prefs_dlg.as_ref(),
                Some(btn),
                true,
            );
        });
    }

    // Choose download folder
    {
        let config = ctx.config.clone();
        let download_dir_row = download_dir_row.clone();
        let parent = ctx.parent.clone();
        choose_dir_btn.connect_clicked(move |_| {
            let file_dialog = gtk4::FileDialog::builder()
                .title(tr("Choose download folder", "Выберите папку загрузок"))
                .modal(true)
                .build();
            let current = config.borrow().download_dir.clone();
            if current.is_dir() {
                file_dialog.set_initial_folder(Some(&gtk4::gio::File::for_path(current)));
            }
            let config = config.clone();
            let download_dir_row = download_dir_row.clone();
            file_dialog.select_folder(Some(&parent), gtk4::gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        download_dir_row.set_subtitle(&path.to_string_lossy());
                        let mut cfg = config.borrow_mut();
                        cfg.download_dir = path;
                        let _ = cfg.save();
                    }
                }
            });
        });
    }

    // Template selection
    {
        let config = ctx.config.clone();
        let custom_template_row = custom_template_row.clone();
        template_row.connect_selected_notify(move |row| {
            let idx = row.selected() as usize;
            if let Some(&preset) = TEMPLATE_PRESETS.get(idx) {
                custom_template_row.set_visible(false);
                custom_template_row.set_text(preset);
                let mut cfg = config.borrow_mut();
                cfg.filename_template = preset.to_string();
                let _ = cfg.save();
            } else {
                custom_template_row.set_visible(true);
            }
        });
    }

    {
        let config = ctx.config.clone();
        custom_template_row.connect_changed(move |entry| {
            let text = entry.text().to_string();
            if !text.trim().is_empty() {
                let mut cfg = config.borrow_mut();
                cfg.filename_template = text;
                let _ = cfg.save();
            }
        });
    }

    // Concurrent downloads
    {
        let config = ctx.config.clone();
        concurrent_row.connect_value_notify(move |row| {
            let mut cfg = config.borrow_mut();
            cfg.max_concurrent = (row.value().round() as u32).clamp(1, 4);
            let _ = cfg.save();
        });
    }

    // Defaults
    {
        let config = ctx.config.clone();
        default_metadata_row.connect_active_notify(move |row| {
            let mut cfg = config.borrow_mut();
            cfg.embed_metadata = row.is_active();
            let _ = cfg.save();
        });
    }
    {
        let config = ctx.config.clone();
        default_thumb_row.connect_active_notify(move |row| {
            let mut cfg = config.borrow_mut();
            cfg.embed_thumbnail = row.is_active();
            let _ = cfg.save();
        });
    }
    {
        let config = ctx.config.clone();
        default_subs_row.connect_active_notify(move |row| {
            let mut cfg = config.borrow_mut();
            cfg.download_subtitles = row.is_active();
            let _ = cfg.save();
        });
    }

    // Cookies & proxy
    {
        let config = ctx.config.clone();
        cookies_row.connect_selected_notify(move |row| {
            if let Some(&c) = BrowserCookies::ALL.get(row.selected() as usize) {
                let mut cfg = config.borrow_mut();
                cfg.cookies_from_browser = c;
                let _ = cfg.save();
            }
        });
    }
    {
        let config = ctx.config.clone();
        proxy_row.connect_changed(move |entry| {
            let mut cfg = config.borrow_mut();
            cfg.proxy = entry.text().to_string();
            let _ = cfg.save();
        });
    }

    // Install / Update yt-dlp with live progress and logs
    {
        let ytdlp_action_btn = ytdlp_action_btn.clone();
        let ytdlp_action_content = ytdlp_action_content.clone();
        let ytdlp_row = ytdlp_row.clone();
        let ytdlp_progress_row = ytdlp_progress_row.clone();
        let ytdlp_pct_label = ytdlp_pct_label.clone();
        let ytdlp_log_expander = ytdlp_log_expander.clone();
        let ytdlp_prefs_log_view = ytdlp_prefs_log_view.clone();
        let ytdlp_prefs_log_scroll = ytdlp_prefs_log_scroll.clone();
        let dialog = dialog.clone();
        let ytdlp_status = ctx.ytdlp_status.clone();
        let on_tools_changed = ctx.on_tools_changed.clone();
        let render_ytdlp_row = render_ytdlp_row.clone();

        ytdlp_action_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            ytdlp_action_content.set_label(tr("Downloading…", "Скачивание…"));
            ytdlp_row.set_subtitle(tr("Downloading yt-dlp…", "Скачивание yt-dlp…"));
            ytdlp_progress_row.set_visible(true);
            ytdlp_progress_row.set_subtitle(tr("Starting…", "Запуск…"));
            ytdlp_pct_label.set_label("0%");
            ytdlp_log_expander.set_visible(true);
            ytdlp_log_expander.set_expanded(true);
            ytdlp_prefs_log_view.buffer().set_text("");

            enum Msg {
                Ev(InstallEvent),
                Done(reelbox_core::Result<ToolStatus>),
            }

            let (tx, rx) = async_channel::unbounded::<Msg>();
            runtime().spawn(async move {
                let tx_cb = tx.clone();
                let res = deps::install_or_update_ytdlp_with_progress(move |ev| {
                    let _ = tx_cb.try_send(Msg::Ev(ev));
                })
                .await;
                let _ = tx.send(Msg::Done(res)).await;
            });

            let btn = btn.clone();
            let ytdlp_row = ytdlp_row.clone();
            let ytdlp_progress_row = ytdlp_progress_row.clone();
            let ytdlp_pct_label = ytdlp_pct_label.clone();
            let ytdlp_prefs_log_view = ytdlp_prefs_log_view.clone();
            let ytdlp_prefs_log_scroll = ytdlp_prefs_log_scroll.clone();
            let dialog = dialog.clone();
            let ytdlp_status = ytdlp_status.clone();
            let on_tools_changed = on_tools_changed.clone();
            let render_ytdlp_row = render_ytdlp_row.clone();

            glib::spawn_future_local(async move {
                while let Ok(msg) = rx.recv().await {
                    match msg {
                        Msg::Ev(InstallEvent::Log(line)) => {
                            append_log_line(&ytdlp_prefs_log_view, &ytdlp_prefs_log_scroll, &line);
                        }
                        Msg::Ev(InstallEvent::Progress { fraction, label }) => {
                            let pct = (fraction * 100.0).round() as i32;
                            ytdlp_pct_label.set_label(&format!("{pct}%"));
                            ytdlp_progress_row.set_subtitle(&label);
                        }
                        Msg::Done(res) => {
                            match res {
                                Ok(st) => {
                                    *ytdlp_status.borrow_mut() = st.clone();
                                    render_ytdlp_row(&st);
                                    on_tools_changed(st.clone());
                                    let ver = st.version.as_deref().unwrap_or("?");
                                    ytdlp_pct_label.set_label("100%");
                                    ytdlp_progress_row.set_subtitle(tr("Completed", "Завершено"));
                                    dialog.add_toast(adw::Toast::new(&format!(
                                        "{} ({ver})",
                                        tr("yt-dlp is ready", "yt-dlp готов")
                                    )));
                                }
                                Err(e) => {
                                    let err_txt = e.to_string();
                                    append_log_line(
                                        &ytdlp_prefs_log_view,
                                        &ytdlp_prefs_log_scroll,
                                        &format!("ERROR: {err_txt}"),
                                    );
                                    render_ytdlp_row(&ytdlp_status.borrow());
                                    ytdlp_row.set_subtitle(&err_txt);
                                    ytdlp_progress_row.set_subtitle(&err_txt);
                                    dialog.add_toast(adw::Toast::new(tr(
                                        "Failed to download yt-dlp",
                                        "Не удалось скачать yt-dlp",
                                    )));
                                }
                            }
                            btn.set_sensitive(true);
                            break;
                        }
                    }
                }
            });
        });
    }

    dialog.present(Some(&ctx.parent));
}

fn append_log_line(view: &gtk4::TextView, scroll: &gtk4::ScrolledWindow, line: &str) {
    let buffer = view.buffer();
    let mut end = buffer.end_iter();
    if buffer.char_count() > 0 {
        buffer.insert(&mut end, "\n");
    }
    buffer.insert(&mut end, line);
    let adj = scroll.vadjustment();
    let scroll_clone = scroll.clone();
    glib::idle_add_local_once(move || {
        let a = scroll_clone.vadjustment();
        a.set_value((a.upper() - a.page_size()).max(0.0));
    });
    let _ = adj;
}
