pub mod inspector;
pub mod line_list;
pub mod preview;
pub mod right_panels;
pub mod state;
pub mod tap_popup;
pub mod widgets;

use crate::ui::line_list::render_line_list;
use crate::ui::preview::render_preview_stage;
use crate::ui::right_panels::{render_right_panels, render_right_rail};
use crate::ui::state::StudioApp;
use crate::ui::tap_popup::render_tap_popup;
use crate::ui::widgets::{BG_ROOT, BORDER_SUBTLE, HINT_YELLOW_RGB, TEXT_MUTED};
use gpui::{
    div, prelude::*, px, rgb, rgba, size, App, Bounds, Context, MouseButton, TitlebarOptions,
    Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;
use std::path::PathBuf;

impl Render for StudioApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let show_hint = self.hover_alpha > 0.02 && self.hover_display.is_some();
        let hint_alpha_u32 = ((self.hover_alpha.clamp(0.0, 1.0)) * 255.0).round() as u32;
        let hint_bar_alpha_u32 = ((self.hover_alpha.clamp(0.0, 1.0)) * 210.0).round() as u32;
        let hint_color = (HINT_YELLOW_RGB << 8) | hint_alpha_u32;
        let bar_color = (HINT_YELLOW_RGB << 8) | hint_bar_alpha_u32;
        let hint_text = self.hover_display.clone().unwrap_or_default();

        div()
            .id("lrc-kara-root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(StudioApp::handle_key_down))
            .on_mouse_move(cx.listener(StudioApp::handle_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(StudioApp::end_resize_drag))
            .on_mouse_up_out(MouseButton::Left, cx.listener(StudioApp::end_resize_drag))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG_ROOT))
            // Main studio workspace: 48px Left Activity Bar (primary) + Center Stage + minimal 48px Right Rail (rare Lyrics/AI)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .child(render_line_list(self, cx))
                    .child(render_preview_stage(self, cx))
                    .when(
                        self.panels.top_right_lyrics || self.panels.bottom_right_ai,
                        |d| d.child(render_right_panels(self, cx)),
                    )
                    .child(render_right_rail(self, cx)),
            )
            // Full-width bottom status bar with softly blooming yellow hover explanations
            .child(
                div()
                    .w_full()
                    .h(px(30.0))
                    .px_3()
                    .bg(rgb(0x11141B))
                    .border_t_1()
                    .border_color(rgb(BORDER_SUBTLE))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .when(show_hint, |d| {
                        d.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(3.0))
                                        .h(px(14.0))
                                        .rounded_full()
                                        .bg(rgba(bar_color)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgba(hint_color))
                                        .truncate()
                                        .child(format!("💡 {}", hint_text)),
                                ),
                        )
                    })
                    .when(!show_hint, |d| {
                        d.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(rgb(TEXT_MUTED))
                                .truncate()
                                .child(self.status_msg.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x5E6678))
                                .child("Passe o mouse em qualquer item para ver a explicação"),
                        )
                    }),
            )
            // Optional Manual-Tap Syllable Spacebar modal overlay
            .when(self.tap_session.is_some(), |d| {
                d.child(render_tap_popup(self, cx))
            })
    }
}

pub fn run_gui(
    lrc: Option<PathBuf>,
    trans: Option<PathBuf>,
    audio: Option<PathBuf>,
    preset: Option<PathBuf>,
) {
    application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            #[cfg(target_os = "linux")]
            if cx.compositor_name() == "Headless" {
                eprintln!(
                    "Aviso: GPUI iniciou em modo Headless (verifique WAYLAND_DISPLAY / DISPLAY)."
                );
            }

            let bounds = Bounds::centered(None, size(px(1480.0), px(820.0)), cx);
            let lrc_c = lrc.clone();
            let trans_c = trans.clone();
            let audio_c = audio.clone();
            let preset_c = preset.clone();

            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("LRC-Kara — Transparent Karaoke Overlay Studio".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    let view = cx.new(|cx| StudioApp::new(lrc_c, trans_c, audio_c, preset_c, cx));
                    let fh = view.read(cx).focus_handle.clone();
                    window.focus(&fh, cx);
                    view
                },
            );
            cx.spawn(async move |cx| {
                if let Err(err) = opening.await {
                    eprintln!("Erro ao abrir janela GPUI: {err:?}");
                    let _ = cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}
