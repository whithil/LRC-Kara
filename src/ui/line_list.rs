use crate::lrc::format_timestamp;
use crate::ui::inspector::{
    render_export_tab, render_motion_sync_tab, render_palette_tab, render_typography_tab,
};
use crate::ui::state::{InspectorTab, StudioApp};
use crate::ui::widgets::{
    collapsible_section, pill_button, rail_icon_button, with_hover_hint, ACCENT, ACCENT_HOVER,
    ACCENT_SOFT, BG_CARD, BG_PANEL, BORDER_SUBTLE, CARD_HOVER, DANGER, DANGER_BG, SUCCESS,
    TEXT_MUTED, TEXT_PRIMARY,
};
use gpui::{div, prelude::*, px, rgb, AnyElement, Context, IntoElement};

/// VS Code / Obsidian-style 48px Left Activity Bar + unified collapsible Left Drawer (290px).
/// Starts collapsed to ONLY the sleek 48px icon rail by default.
pub fn render_line_list(app: &StudioApp, cx: &mut Context<StudioApp>) -> impl IntoElement {
    let has_audio = app.audio_path.is_some();
    let left_open = app.panels.left_panel;
    let active_tab = app.active_tab;
    let line_count_str = app.lines.len().to_string();

    let toggle_left_tab = |tab: InspectorTab| {
        move |this: &mut StudioApp, _: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut Context<StudioApp>| {
            this.commit_edit();
            if this.panels.left_panel && this.active_tab == tab {
                this.panels.left_panel = false;
            } else {
                this.active_tab = tab;
                this.panels.left_panel = true;
            }
            cx.notify();
        }
    };

    // Always-visible 48px Left Activity Bar (primary workspace panels!)
    let left_rail = div()
        .w(px(48.0))
        .h_full()
        .py_2()
        .bg(rgb(0x12151C))
        .border_r_1()
        .border_color(rgb(BORDER_SUBTLE))
        .flex()
        .flex_col()
        .items_center()
        .justify_between()
        // Top group: 5 primary studio panels
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .child(rail_icon_button(
                    "rail-left-lines",
                    "♪",
                    Some(line_count_str),
                    left_open && active_tab == InspectorTab::Lines,
                    if has_audio { Some(SUCCESS) } else { None },
                    true,
                    "Arquivos & Linhas da Letra: abrir áudio/LRC, mesclar tradução, salvar LRC e navegar pelos versos.",
                    toggle_left_tab(InspectorTab::Lines),
                    cx,
                ))
                .child(rail_icon_button(
                    "rail-left-pal",
                    "🎨",
                    None,
                    left_open && active_tab == InspectorTab::Palette,
                    None,
                    true,
                    "Paleta & Cores: temas prontos, RGB/Hex por elemento, brilho (glow), contorno e sombra.",
                    toggle_left_tab(InspectorTab::Palette),
                    cx,
                ))
                .child(rail_icon_button(
                    "rail-left-typo",
                    "Aa",
                    None,
                    left_open && active_tab == InspectorTab::Typography,
                    None,
                    true,
                    "Texto & Resolução: orientação Horizontal/Vertical/Custom, fonte, tamanhos e posições.",
                    toggle_left_tab(InspectorTab::Typography),
                    cx,
                ))
                .child(rail_icon_button(
                    "rail-left-sync",
                    "⏱",
                    None,
                    left_open && active_tab == InspectorTab::MotionSync,
                    None,
                    true,
                    "Sync & Animação: modo vocal/linear, offset global, suavização da varredura e cartão de abertura.",
                    toggle_left_tab(InspectorTab::MotionSync),
                    cx,
                ))
                .child(rail_icon_button(
                    "rail-left-exp",
                    "⤓",
                    None,
                    left_open && active_tab == InspectorTab::Export,
                    if app.export_job.is_some() { Some(ACCENT) } else { None },
                    true,
                    "Exportar Vídeo: formato transparente (WebM/MOV), FPS, qualidade CRF, presets JSON e renderização.",
                    toggle_left_tab(InspectorTab::Export),
                    cx,
                )),
        )
        // Bottom group: quick file shortcuts (VS Code style)
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .child(div().w(px(24.0)).h(px(1.0)).bg(rgb(BORDER_SUBTLE)))
                .child(rail_icon_button(
                    "rail-quick-audio",
                    "♫",
                    None,
                    false,
                    if has_audio { Some(SUCCESS) } else { None },
                    true,
                    "Atalho rápido: abrir arquivo de música (FLAC, MP3, WAV, OGG ou M4A).",
                    |this, _, _, cx| {
                        this.open_audio_dialog(cx);
                    },
                    cx,
                ))
                .child(rail_icon_button(
                    "rail-quick-save",
                    "💾",
                    None,
                    false,
                    None,
                    true,
                    "Atalho rápido: salvar a letra editada (.lrc) com seus tempos manuais e offset global.",
                    |this, _, _, cx| {
                        this.save_lrc_dialog(cx);
                    },
                    cx,
                )),
        );

    let drawer_title = match active_tab {
        InspectorTab::Lines => "Arquivos & Linhas",
        InspectorTab::Palette => "Paleta & Cores",
        InspectorTab::Typography => "Texto & Resolução",
        InspectorTab::MotionSync => "Sync & Animação",
        InspectorTab::Export => "Exportar Vídeo",
    };

    let drawer_body: Option<AnyElement> = if left_open {
        Some(match active_tab {
            InspectorTab::Lines => render_lines_drawer_body(app, cx),
            InspectorTab::Palette => wrap_scrollable_body(render_palette_tab(app, cx)),
            InspectorTab::Typography => wrap_scrollable_body(render_typography_tab(app, cx)),
            InspectorTab::MotionSync => wrap_scrollable_body(render_motion_sync_tab(app, cx)),
            InspectorTab::Export => wrap_scrollable_body(render_export_tab(app, cx)),
        })
    } else {
        None
    };

    div()
        .h_full()
        .flex()
        .flex_row()
        .child(left_rail)
        .when_some(drawer_body, |d, body| {
            d.child(
                div()
                    .w(px(290.0))
                    .h_full()
                    .flex()
                    .flex_col()
                    .bg(rgb(BG_PANEL))
                    .border_r_1()
                    .border_color(rgb(BORDER_SUBTLE))
                    .p_2p5()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pb_1p5()
                            .border_b_1()
                            .border_color(rgb(BORDER_SUBTLE))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(rgb(TEXT_PRIMARY))
                                    .child(drawer_title),
                            )
                            .child(pill_button(
                                "btn-min-left",
                                "◂",
                                false,
                                "Minimiza este painel de volta para a barra de ícones de 48px à esquerda.",
                                |this, _, _, cx| {
                                    this.panels.left_panel = false;
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    .child(body),
            )
        })
}

fn wrap_scrollable_body(content: AnyElement) -> AnyElement {
    div()
        .id("left-inspector-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_2()
        .child(content)
        .into_any_element()
}

fn render_lines_drawer_body(app: &StudioApp, cx: &mut Context<StudioApp>) -> AnyElement {
    let mut list_items = Vec::with_capacity(app.lines.len());
    for (idx, line) in app.lines.iter().enumerate() {
        let is_sel = idx == app.selected_line;
        let ts = format_timestamp(line.lrc_start);
        let top = line.top_text.clone();
        let bot = line.bottom_text.clone();
        let is_manual = line.manual_sync;

        list_items.push(with_hover_hint(
            div()
                .id(("line-row", idx))
                .px_2()
                .py_1p5()
                .rounded_md()
                .cursor_pointer()
                .border_1()
                .border_color(rgb(if is_sel { ACCENT } else { 0x202531 }))
                .bg(rgb(if is_sel { ACCENT_SOFT } else { BG_CARD }))
                .hover(|s| s.bg(rgb(if is_sel { ACCENT_HOVER } else { CARD_HOVER })))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_line(idx);
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .text_xs()
                        .child(
                            div()
                                .text_color(rgb(if is_sel { ACCENT } else { TEXT_MUTED }))
                                .child(if is_manual {
                                    format!("#{:02} [{}] 🔒", idx + 1, ts)
                                } else {
                                    format!("#{:02} [{}]", idx + 1, ts)
                                }),
                        )
                        .child(
                            div()
                                .text_color(rgb(TEXT_MUTED))
                                .child(format!("{:.1}s", (line.sing_end - line.sing_start).max(0.0))),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(TEXT_PRIMARY))
                        .truncate()
                        .child(top),
                )
                .when(!bot.is_empty(), |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT_MUTED))
                            .truncate()
                            .child(bot),
                    )
                }),
            "Clique em uma linha para selecioná-la no preview e editar texto ou tempos de sincronismo (🔒 indica sync manual protegido).",
            cx,
        ));
    }

    let files_open = app.panels.files;
    let has_audio = app.audio_path.is_some();

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap_2()
        .when(!app.ffmpeg_ok, |d| {
            d.child(
                div()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(DANGER_BG))
                    .border_1()
                    .border_color(rgb(DANGER))
                    .text_xs()
                    .text_color(rgb(0xE8B2BA))
                    .child("⚠ ffmpeg não encontrado no PATH. Instale o ffmpeg para exportar vídeos."),
            )
        })
        .child(collapsible_section(
            "sec-files",
            "Arquivos",
            if has_audio {
                Some("Áudio ✓".to_string())
            } else {
                None
            },
            files_open,
            "Abre ou recolhe os botões de carregar áudio, letras (.lrc), tradução separada e salvar arquivo LRC editado.",
            |this, _, _, cx| {
                this.panels.files = !this.panels.files;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .child(pill_button(
                        "btn-load-lrc",
                        "Abrir LRC",
                        false,
                        "Carrega um arquivo .lrc (ou .txt) local com a letra sincronizada da música.",
                        |this, _, _, cx| {
                            this.open_lrc_dialog(cx);
                        },
                        cx,
                    ))
                    .child(pill_button(
                        "btn-load-trans",
                        "+ Tradução",
                        false,
                        "Mescla um segundo arquivo .lrc de tradução na linha inferior, casando automaticamente pelos timestamps.",
                        |this, _, _, cx| {
                            this.open_trans_lrc_dialog(cx);
                        },
                        cx,
                    ))
                    .child(pill_button(
                        "btn-load-audio",
                        "Abrir Áudio",
                        has_audio,
                        "Abre uma música (FLAC, MP3, WAV, OGG ou M4A) para ouvir no estúdio, analisar a voz e incluir na exportação.",
                        |this, _, _, cx| {
                            this.open_audio_dialog(cx);
                        },
                        cx,
                    ))
                    .child(pill_button(
                        "btn-save-lrc",
                        "Salvar LRC",
                        false,
                        "Salva todas as suas edições de texto, tempos manuais e offset global em um novo arquivo .lrc.",
                        |this, _, _, cx| {
                            this.save_lrc_dialog(cx);
                        },
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        ))
        .child(
            div()
                .id("lines-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_1p5()
                .children(list_items),
        )
        .into_any_element()
}
