use crate::lrc::format_timestamp;
use crate::ui::state::StudioApp;
use crate::ui::widgets::{
    pill_button, with_hover_hint, ACCENT, ACCENT_HOVER, ACCENT_SOFT, BG_CARD, BG_PANEL,
    BORDER_SUBTLE, HINT_YELLOW_RGB, SUCCESS, TEXT_MUTED, TEXT_PRIMARY,
};
use gpui::{div, prelude::*, px, rgb, rgba, AnyElement, Context};

pub fn render_tap_popup(app: &StudioApp, cx: &mut Context<StudioApp>) -> AnyElement {
    let Some(ref sess) = app.tap_session else {
        return div().into_any_element();
    };

    let line_idx = sess.line_idx;
    let total_lines = app.lines.len();
    let n_syl = sess.syllables.len();
    let n_st = sess.stamps.len();
    let done = n_st > n_syl && n_syl > 0;
    let awaiting_end = n_st == n_syl && n_syl > 0;
    let is_playing = app.audio_player.is_playing() || sess.local_clock.is_some();
    let cur_t = app.tap_current_eff_time();
    let bottom_text = app
        .lines
        .get(line_idx)
        .map(|l| l.bottom_text.clone())
        .unwrap_or_default();

    let mut chips = Vec::with_capacity(n_syl + 1);
    for (idx, (_, _, label)) in sess.syllables.iter().enumerate() {
        let stamped = idx < n_st;
        let is_next = idx == n_st;
        let ts_label = if stamped {
            format!("{:.2}s", sess.stamps[idx])
        } else if is_next {
            "PRÓXIMA".to_string()
        } else {
            "—".to_string()
        };

        let (border_col, bg_col, txt_col) = if is_next {
            (HINT_YELLOW_RGB, 0x2B271A, 0xFFF3C4)
        } else if stamped {
            (SUCCESS, 0x1A2922, 0xCBE8D7)
        } else {
            (BORDER_SUBTLE, BG_CARD, TEXT_PRIMARY)
        };

        chips.push(
            div()
                .px_2p5()
                .py_1p5()
                .rounded_md()
                .border_1()
                .border_color(rgb(border_col))
                .bg(rgb(bg_col))
                .flex()
                .flex_col()
                .items_center()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(if is_next {
                            gpui::FontWeight::BOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .text_color(rgb(txt_col))
                        .child(label.clone()),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(rgb(if is_next {
                            HINT_YELLOW_RGB
                        } else if stamped {
                            SUCCESS
                        } else {
                            TEXT_MUTED
                        }))
                        .child(ts_label),
                ),
        );
    }

    // Final end-of-line chip
    if n_syl > 0 {
        let (border_col, bg_col, txt_col) = if awaiting_end {
            (HINT_YELLOW_RGB, 0x2B271A, 0xFFF3C4)
        } else if done {
            (SUCCESS, 0x1A2922, 0xCBE8D7)
        } else {
            (BORDER_SUBTLE, 0x141720, TEXT_MUTED)
        };
        let end_ts = if done {
            format!("{:.2}s", sess.stamps[n_syl])
        } else if awaiting_end {
            "ESPAÇO".to_string()
        } else {
            "fim".to_string()
        };
        chips.push(
            div()
                .px_2p5()
                .py_1p5()
                .rounded_md()
                .border_1()
                .border_color(rgb(border_col))
                .bg(rgb(bg_col))
                .flex()
                .flex_col()
                .items_center()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(txt_col))
                        .child("⏹ Fim"),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(rgb(if awaiting_end {
                            HINT_YELLOW_RGB
                        } else if done {
                            SUCCESS
                        } else {
                            TEXT_MUTED
                        }))
                        .child(end_ts),
                ),
        );
    }

    let cta_label = if done {
        "✓ Linha Cravada! Clique em Próxima Linha ▶ (ou tecla N)"
    } else if awaiting_end {
        "ESPAÇO — CRAVAR FIM DA LINHA"
    } else {
        "ESPAÇO — CRAVAR SÍLABA AGORA"
    };

    div()
        .id("tap-popup-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .bg(rgba(0x07090ED8))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(690.0))
                .max_w(px(720.0))
                .p_4()
                .rounded_lg()
                .bg(rgb(BG_PANEL))
                .border_1()
                .border_color(rgb(ACCENT))
                .shadow_lg()
                .flex()
                .flex_col()
                .gap_3()
                // Header
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pb_2()
                        .border_b_1()
                        .border_color(rgb(BORDER_SUBTLE))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(rgb(TEXT_PRIMARY))
                                        .child(format!(
                                            "🎹 Manual-Tap de Sílabas — Linha #{}/{}",
                                            line_idx + 1,
                                            total_lines
                                        )),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgb(BG_CARD))
                                        .text_xs()
                                        .text_color(rgb(if done { SUCCESS } else { ACCENT }))
                                        .child(if done {
                                            "✓ Completa".to_string()
                                        } else {
                                            format!("{}/{} sílabas", n_st.min(n_syl), n_syl)
                                        }),
                                ),
                        )
                        .child(pill_button(
                            "tap-close-x",
                            "✕ Fechar (Esc)",
                            false,
                            "Fecha o popup mantendo todas as sílabas já cravadas salvas imediatamente no projeto.",
                            |this, _, _, cx| {
                                this.close_tap_popup();
                                cx.notify();
                            },
                            cx,
                        )),
                )
                // Friendly yellow instruction bar
                .child(
                    div()
                        .px_3()
                        .py_1p5()
                        .rounded_md()
                        .bg(rgb(0x1D1B14))
                        .border_1()
                        .border_color(rgb(0x4A4024))
                        .text_xs()
                        .text_color(rgb(HINT_YELLOW_RGB))
                        .child("💡 Aperte [Enter] para tocar a música com 1.5s de preparo e aperte [ESPAÇO] no ritmo de cada sílaba destacada. Cada toque já salva na hora!"),
                )
                // Syllable chips
                .child(
                    div()
                        .p_3()
                        .rounded_md()
                        .bg(rgb(0x11141B))
                        .border_1()
                        .border_color(rgb(BORDER_SUBTLE))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().flex().flex_wrap().gap_1p5().children(chips))
                        .when(!bottom_text.is_empty(), |d| {
                            d.child(
                                div()
                                    .pt_1()
                                    .border_t_1()
                                    .border_color(rgb(0x202532))
                                    .text_xs()
                                    .text_color(rgb(TEXT_MUTED))
                                    .child(format!("Tradução: {}", bottom_text)),
                            )
                        }),
                )
                // Big Spacebar tap button + live clock
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(with_hover_hint(
                            div()
                                .id("tap-big-space-btn")
                                .flex_1()
                                .py_2p5()
                                .rounded_md()
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .border_1()
                                .border_color(rgb(if done { SUCCESS } else { ACCENT }))
                                .bg(rgb(if done { 0x1A2922 } else { ACCENT_SOFT }))
                                .hover(|s| s.bg(rgb(if done { 0x22362C } else { ACCENT_HOVER })))
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(rgb(if done { 0xCBE8D7 } else { 0xF4F7FC }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if done {
                                        this.tap_switch_line(1);
                                    } else {
                                        this.tap_stamp_syllable();
                                    }
                                    cx.notify();
                                }))
                                .child(cta_label),
                            "Você pode apertar a tecla ESPAÇO no teclado ou clicar neste botão para cravar o instante exato da sílaba atual.",
                            cx,
                        ))
                        .child(
                            div()
                                .px_3()
                                .py_2p5()
                                .rounded_md()
                                .bg(rgb(BG_CARD))
                                .border_1()
                                .border_color(rgb(BORDER_SUBTLE))
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(TEXT_PRIMARY))
                                .child(format!("⏱ {}", format_timestamp(cur_t))),
                        ),
                )
                // Controls footer
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1()
                                .child(pill_button(
                                    "tap-play-preroll",
                                    if is_playing {
                                        "↺ Tocar (−1.5s)"
                                    } else {
                                        "▶ Tocar (−1.5s)"
                                    },
                                    is_playing,
                                    "Inicia a música 1.5s antes desta linha para você entrar no ritmo (atalho: Enter).",
                                    |this, _, _, cx| {
                                        this.tap_play_with_preroll();
                                        cx.notify();
                                    },
                                    cx,
                                ))
                                .child(pill_button(
                                    "tap-pause",
                                    "⏸ Pausar",
                                    false,
                                    "Pausa a reprodução do áudio.",
                                    |this, _, _, cx| {
                                        this.audio_player.pause();
                                        if let Some(ref mut s) = this.tap_session {
                                            s.local_clock = None;
                                        }
                                        cx.notify();
                                    },
                                    cx,
                                ))
                                .child(pill_button(
                                    "tap-undo",
                                    "↶ Desfazer",
                                    false,
                                    "Desfaz o último toque de sílaba (atalho: Backspace).",
                                    |this, _, _, cx| {
                                        this.tap_undo_last();
                                        cx.notify();
                                    },
                                    cx,
                                ))
                                .child(pill_button(
                                    "tap-restart",
                                    "↺ Reiniciar",
                                    false,
                                    "Limpa os toques desta linha e volta 1.5s antes para tentar de novo (atalho: R).",
                                    |this, _, _, cx| {
                                        this.tap_restart_line();
                                        cx.notify();
                                    },
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(pill_button(
                                    "tap-prev-line",
                                    "◀ Linha Ant.",
                                    false,
                                    "Vai para a linha anterior sem fechar o popup (atalho: seta ← ou P).",
                                    |this, _, _, cx| {
                                        this.tap_switch_line(-1);
                                        cx.notify();
                                    },
                                    cx,
                                ))
                                .child(pill_button(
                                    "tap-next-line",
                                    "Próxima ▶",
                                    false,
                                    "Avança para a próxima linha para continuar cravando sílabas (atalho: seta → ou N).",
                                    |this, _, _, cx| {
                                        this.tap_switch_line(1);
                                        cx.notify();
                                    },
                                    cx,
                                )),
                        ),
                ),
        )
        .into_any_element()
}
