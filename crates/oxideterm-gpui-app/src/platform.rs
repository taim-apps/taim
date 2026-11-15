use gpui::{KeyBinding, Menu, MenuItem, SystemMenuType};
pub use oxideterm_gpui_platform::{window_options, workspace_window_options_with_bounds};
use oxideterm_i18n::I18n;
use oxideterm_settings::PersistedSettings;

use crate::{
    CloseOtherTabs, ClosePane, CloseTab, CommandPalette, Copy, Cut, Find, FindNext, FindPrev,
    FontDecrease, FontIncrease, FontReset, NewConnection, NextTab, OpenSettings, PaletteAiSidebar,
    PaletteBroadcast, PaletteCancelReconnect, PaletteDisconnectAll, PaletteEventLog,
    PaletteHealthCheck, PaletteReconnectAll, PaletteResetPanes, Paste, PrevTab, Quit,
    ShowMainWindow, ShowShortcuts, SplitHorizontal, SplitVertical,
    TerminalRecording, ToggleSidebar, ZenMode,
};
#[cfg(not(feature = "app-store-distribution"))]
use crate::{NewTerminal, PaletteCleanupDead, PaletteDetachTerminal, ShellLauncher};

#[cfg(target_os = "macos")]
gpui::actions!(oxideterm, [Hide, HideOthers, Minimize, MinimizeAll]);

#[cfg(target_os = "macos")]
pub(crate) fn install_window_actions(cx: &mut gpui::App) {
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &Minimize, cx| {
        if let Some(handle) = cx.active_window() {
            // 快捷键派发已经借用了当前窗口，等派发结束后再更新它。
            cx.defer(move |cx| {
                // 延迟执行时窗口可能已经关闭。
                let _ = handle.update(cx, |_, window, _| window.minimize_window());
            });
        }
    });
    cx.on_action(|_: &MinimizeAll, cx| {
        let windows = cx.windows();
        cx.defer(move |cx| {
            for handle in windows {
                let _ = handle.update(cx, |_, window, _| window.minimize_window());
            }
        });
    });
}

pub(crate) fn app_menus(settings: &PersistedSettings) -> Vec<Menu> {
    let i18n = I18n::new(crate::workspace::locale_from_settings(
        settings.general.language,
    ));
    vec![
        Menu {
            disabled: false,
            name: i18n.t("menu.app").into(),
            items: vec![
                MenuItem::action(i18n.t("menu.show_main_window"), ShowMainWindow),
                MenuItem::separator(),
                MenuItem::os_submenu(i18n.t("menu.services"), SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action(i18n.t("command_palette.title"), CommandPalette),
                MenuItem::action(i18n.t("menu.settings"), OpenSettings),
                MenuItem::separator(),
                MenuItem::action(
                    i18n.t("command_palette.cmd_show_shortcuts"),
                    ShowShortcuts,
                ),
                MenuItem::separator(),
                #[cfg(target_os = "macos")]
                MenuItem::action(i18n.t("settings_view.keybindings.actions.app.hide"), Hide),
                #[cfg(target_os = "macos")]
                MenuItem::action(
                    i18n.t("settings_view.keybindings.actions.app.hideOthers"),
                    HideOthers,
                ),
                #[cfg(target_os = "macos")]
                MenuItem::separator(),
                MenuItem::action(i18n.t("menu.quit"), Quit),
            ],
        },
        Menu {
            disabled: false,
            name: i18n.t("menu.edit").into(),
            items: vec![
                MenuItem::action(i18n.t("menu.cut"), Cut),
                MenuItem::action(i18n.t("menu.copy"), Copy),
                MenuItem::action(i18n.t("menu.paste"), Paste),
                MenuItem::separator(),
                MenuItem::action(i18n.t("menu.find"), Find),
                MenuItem::action(i18n.t("menu.find_next"), FindNext),
                MenuItem::action(i18n.t("menu.find_previous"), FindPrev),
            ],
        },
        Menu {
            disabled: false,
            name: i18n.t("menu.terminal").into(),
            items: {
                let mut items: Vec<gpui::MenuItem> = Vec::new();
                #[cfg(not(feature = "app-store-distribution"))]
                {
                    items.push(MenuItem::action(
                        i18n.t("command_palette.cmd_new_terminal"),
                        NewTerminal,
                    ));
                    items.push(MenuItem::action(
                        i18n.t("command_palette.cmd_shell_launcher"),
                        ShellLauncher,
                    ));
                }
                items.push(MenuItem::action(
                    i18n.t("command_palette.cmd_new_connection"),
                    NewConnection,
                ));
                items.push(MenuItem::separator());
                items.push(MenuItem::action(i18n.t("menu.split_horizontal"), SplitHorizontal));
                items.push(MenuItem::action(i18n.t("menu.split_vertical"), SplitVertical));
                items.push(MenuItem::action(i18n.t("menu.close_pane"), ClosePane));
                items.push(MenuItem::separator());
                items.push(MenuItem::action(
                    i18n.t("command_palette.cmd_broadcast_toggle"),
                    PaletteBroadcast,
                ));
                items.push(MenuItem::action(
                    i18n.t("settings_view.keybindings.actions.terminal.recording"),
                    TerminalRecording,
                ));
                #[cfg(not(feature = "app-store-distribution"))]
                {
                    items.push(MenuItem::action(
                        i18n.t("command_palette.cmd_detach_terminal"),
                        PaletteDetachTerminal,
                    ));
                    items.push(MenuItem::action(
                        i18n.t("command_palette.cmd_cleanup_dead"),
                        PaletteCleanupDead,
                    ));
                }
                items.push(MenuItem::separator());
                items.push(MenuItem::action(
                    i18n.t("command_palette.cmd_reset_panes"),
                    PaletteResetPanes,
                ));
                items
            },
        },
        Menu {
            disabled: false,
            name: i18n.t("menu.view").into(),
            items: vec![
                MenuItem::action(i18n.t("command_palette.title"), CommandPalette),
                MenuItem::action(i18n.t("command_palette.cmd_toggle_sidebar"), ToggleSidebar),
                MenuItem::action(i18n.t("command_palette.cmd_toggle_panel"), PaletteEventLog),
                MenuItem::action(
                    i18n.t("command_palette.cmd_toggle_ai_sidebar"),
                    PaletteAiSidebar,
                ),
                MenuItem::separator(),
                MenuItem::action(i18n.t("command_palette.cmd_font_increase"), FontIncrease),
                MenuItem::action(i18n.t("command_palette.cmd_font_decrease"), FontDecrease),
                MenuItem::action(i18n.t("command_palette.cmd_font_reset"), FontReset),
                MenuItem::separator(),
                MenuItem::action(i18n.t("command_palette.cmd_zen_mode"), ZenMode),
            ],
        },
        Menu {
            disabled: false,
            name: i18n.t("command_palette.cmd_sidebar_connections").into(),
            items: vec![
                MenuItem::action(
                    i18n.t("command_palette.cmd_disconnect_all"),
                    PaletteDisconnectAll,
                ),
                MenuItem::action(
                    i18n.t("command_palette.cmd_reconnect_all"),
                    PaletteReconnectAll,
                ),
                MenuItem::action(
                    i18n.t("command_palette.cmd_cancel_reconnect"),
                    PaletteCancelReconnect,
                ),
                MenuItem::separator(),
                MenuItem::action(
                    i18n.t("command_palette.cmd_health_check"),
                    PaletteHealthCheck,
                ),
            ],
        },
        Menu {
            disabled: false,
            name: i18n.t("menu.window").into(),
            items: vec![
                MenuItem::action(i18n.t("menu.show_main_window"), ShowMainWindow),
                MenuItem::separator(),
                MenuItem::action(i18n.t("menu.close_tab"), CloseTab),
                MenuItem::action(
                    i18n.t("command_palette.cmd_close_other_tabs"),
                    CloseOtherTabs,
                ),
                MenuItem::separator(),
                MenuItem::action(i18n.t("menu.next_tab"), NextTab),
                MenuItem::action(i18n.t("menu.previous_tab"), PrevTab),
            ],
        },
    ]
}

pub(crate) fn app_key_bindings(settings: &PersistedSettings) -> Vec<KeyBinding> {
    crate::keybindings::startup_key_bindings(&settings.keybindings.overrides)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxideterm_settings::Language;

    #[test]
    fn native_menu_labels_follow_saved_language() {
        let mut settings = PersistedSettings::default();
        for (language, edit, terminal) in [
            (Language::En, "Edit", "Terminal"),
            (Language::ZhCn, "编辑", "终端"),
        ] {
            settings.general.language = language;
            let menus = app_menus(&settings);
            assert_eq!(menus[1].name.as_ref(), edit);
            assert_eq!(menus[2].name.as_ref(), terminal);
        }
    }

    #[test]
    fn window_menu_exposes_show_main_window_in_every_locale() {
        // App / Edit / Terminal / View / Connections / Window — the Window menu
        // is the last one in the current top-level layout and the natural home
        // for the re-open entry per App Store Guideline 4.
        const WINDOW_MENU_INDEX: usize = 5;
        let mut settings = PersistedSettings::default();
        for language in [
            Language::En,
            Language::ZhCn,
            Language::ZhTw,
            Language::De,
            Language::EsEs,
            Language::FrFr,
            Language::It,
            Language::Ja,
            Language::Ko,
            Language::PtBr,
            Language::Vi,
        ] {
            settings.general.language = language;
            let menus = app_menus(&settings);
            let window_menu = menus.get(WINDOW_MENU_INDEX).expect("Window menu should exist");
            let first = window_menu
                .items
                .first()
                .expect("Window menu should have at least one item");
            let expected = I18n::new(crate::workspace::locale_from_settings(language))
                .t("menu.show_main_window");
            match first {
                MenuItem::Action { name, .. } => {
                    assert_eq!(
                        name.as_ref(),
                        expected,
                        "Window menu first item should reflect menu.show_main_window for {language:?}",
                    );
                }
                _ => panic!("expected MenuItem::Action as first Window menu item"),
            }
        }
    }

    #[test]
    fn app_menu_opens_with_show_main_window_as_the_first_item_in_every_locale() {
        // App Store Guideline 4 要求重新打开主窗口的入口便于发现，
        // macOS HIG 把"Show Main Window"放在 App 菜单的最顶端：离开
        // 主菜单标题最近、且不会出现被 Services / Quit 挤到中间的情况。
        const APP_MENU_INDEX: usize = 0;
        let mut settings = PersistedSettings::default();
        for language in [
            Language::En,
            Language::ZhCn,
            Language::ZhTw,
            Language::De,
            Language::EsEs,
            Language::FrFr,
            Language::It,
            Language::Ja,
            Language::Ko,
            Language::PtBr,
            Language::Vi,
        ] {
            settings.general.language = language;
            let menus = app_menus(&settings);
            let app_menu = menus.get(APP_MENU_INDEX).expect("App menu should exist");
            let expected_show = I18n::new(crate::workspace::locale_from_settings(language))
                .t("menu.show_main_window");

            let first = app_menu
                .items
                .first()
                .expect("App menu should have at least one item");
            match first {
                MenuItem::Action { name, .. } => assert_eq!(
                    name.as_ref(),
                    expected_show,
                    "App menu should open with Show Main Window for {language:?}",
                ),
                _ => panic!(
                    "expected MenuItem::Action as the first App menu item for {language:?}"
                ),
            }
        }
    }
}
