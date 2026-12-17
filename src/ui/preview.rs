use crate::lrc::format_timestamp;
use crate::model::{BackdropMode, CanvasPreset, LyricLine};
use crate::ui::state::{EditField, PreviewMode, ResizeAxis, StudioApp};
use crate::ui::widgets::{
    collapsible_section, editable_box, pill_button, with_hover_hint, ACCENT, BG_INPUT, BG_PANEL,
    BG_ROOT, BORDER_FOCUS, BORDER_SUBTLE, DANGER, DANGER_BG, TEXT_MUTED, TEXT_PRIMARY, TRACK_BG,
};
use gpui::{
    div, img, prelude::*, px, rgb, Context, CursorStyle, IntoElement, MouseButton, MouseDownEvent,
};

pub fn render_preview_stage(app: &StudioApp, cx: &mut Context<StudioApp>) -> impl IntoElement {
    let w = app.style.width as f32;
    let h = app.style.height as f32;
    // Dynamically scale preview larger (1:1 crisp 850x120!) when side panels are collapsed
    let open_drawers = usize::from(app.panels.left_panel)
        + usize::from(app.panels.top_right_lyrics || app.panels.bottom_right_ai);
    let max_w = match open_drawers {
        0 => 960.0,
        1 => 760.0,
        _ => 580.0,
    };
    let scale = (max_w / w).min(290.0 / h).min(1.0);
    let disp_w = (w * scale).max(110.0);
    let disp_h = (h * scale).max(60.0);
    let is_dragging = app.drag_resize.is_some();

    let is_playing = app.audio_player.is_playing();
    let cur_line = app.lines.get(app.selected_line);
    let cur_manual = cur_line.map(|l| l.manual_sync).unwrap_or(false);
    let line_editor_open = app.panels.line_editor;
    let sel_idx = app.selected_line;

    let field_val = |field: EditField, fallback: String| -> (String, bool) {
        if app.active_field == Some(field) {
            (app.edit_buffer.clone(), true)
        } else {
            (fallback, false)
        }
    };

    let (top_val, top_ed) = field_val(
        EditField::LineTop,
        cur_line.map(|l| l.top_text.clone()).unwrap_or_default(),
    );
    let (bot_val, bot_ed) = field_val(
        EditField::LineBottom,
        cur_line.map(|l| l.bottom_text.clone()).unwrap_or_default(),
    );
    let (lrc_s_val, lrc_s_ed) = field_val(
        EditField::LineStart,
        cur_line
            .map(|l| format!("{:.2}", l.lrc_start))
            .unwrap_or_else(|| "0.00".into()),
    );
    let (sing_s_val, sing_s_ed) = field_val(
        EditField::LineSingStart,
        cur_line
            .map(|l| format!("{:.2}", l.sing_start))
            .unwrap_or_else(|| "0.00".into()),
    );
    let (sing_e_val, sing_e_ed) = field_val(
        EditField::LineSingEnd,
        cur_line
            .map(|l| format!("{:.2}", l.sing_end))
            .unwrap_or_else(|| "0.00".into()),
    );

    let time_frac = if app.total_duration > 0.01 {
        (app.current_time / app.total_duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    let (w_val, w_ed) = field_val(EditField::CanvasWidth, app.style.width.to_string());
    let (h_val, h_ed) = field_val(EditField::CanvasHeight, app.style.height.to_string());

    div()
        .flex_1()
        .min_w(px(440.0))
        .h_full()
        .flex()
        .flex_col()
        .bg(rgb(BG_ROOT))
        .p_3()
        .gap_2p5()
        // Top stage bar: Backdrop switcher + Orientation Toggle + XXX × YYY inline inputs
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().text_xs().text_color(rgb(TEXT_MUTED)).pr_1().child("Fundo:"))
                        .children(BackdropMode::ALL.iter().map(|&mode| {
                            pill_button(
                                ("backdrop", mode as usize),
                                mode.label(),
                                app.backdrop == mode,
                                "Altera apenas o fundo de visualização do estúdio para testar contraste (o vídeo exportado continua 100% transparente).",
                                move |this, _, _, cx| {
                                    this.backdrop = mode;
                                    this.mark_dirty();
                                    cx.notify();
                                },
                                cx,
                            )
                        })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .children(CanvasPreset::ALL.iter().map(|&preset| {
                            let hint = match preset {
                                CanvasPreset::Horizontal => "Formato Horizontal padrão (850 × 120 px) — ideal para vídeos de YouTube, lives e overlays widescreen.",
                                CanvasPreset::Vertical => "Formato Vertical para celular (480 × 850 px) — quebra automática de texto para TikTok, Reels e Shorts.",
                                CanvasPreset::Custom => "Tamanho personalizado — digite a largura × altura ao lado ou arraste as bordas do preview com o mouse.",
                            };
                            pill_button(
                                ("stage-preset", preset as usize),
                                preset.short_label(),
                                app.style.canvas_preset == preset,
                                hint,
                                move |this, _, _, cx| {
                                    this.set_canvas_preset(preset);
                                    cx.notify();
                                },
                                cx,
                            )
                        }))
                        .child(with_hover_hint(
                            div()
                                .id("stage-edit-w")
                                .w(px(50.0))
                                .px_1p5()
                                .py_1()
                                .rounded_sm()
                                .bg(rgb(BG_INPUT))
                                .border_1()
                                .border_color(rgb(if w_ed { BORDER_FOCUS } else { BORDER_SUBTLE }))
                                .text_xs()
                                .text_color(rgb(TEXT_PRIMARY))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.begin_edit(EditField::CanvasWidth);
                                    cx.notify();
                                }))
                                .child(if w_ed { format!("{}▎", w_val) } else { w_val }),
                            "Largura do vídeo em pixels (ajustada automaticamente para número par). Clique, digite e já aplica ao vivo.",
                            cx,
                        ))
                        .child(div().text_xs().text_color(rgb(TEXT_MUTED)).child("×"))
                        .child(with_hover_hint(
                            div()
                                .id("stage-edit-h")
                                .w(px(50.0))
                                .px_1p5()
                                .py_1()
                                .rounded_sm()
                                .bg(rgb(BG_INPUT))
                                .border_1()
                                .border_color(rgb(if h_ed { BORDER_FOCUS } else { BORDER_SUBTLE }))
                                .text_xs()
                                .text_color(rgb(TEXT_PRIMARY))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.begin_edit(EditField::CanvasHeight);
                                    cx.notify();
                                }))
                                .child(if h_ed { format!("{}▎", h_val) } else { h_val }),
                            "Altura do vídeo em pixels (ajustada automaticamente para número par). Clique, digite e já aplica ao vivo.",
                            cx,
                        )),
                ),
        )
        // Main WYSIWYG Preview Canvas with Mouse-Draggable Resize Handles
        .child(
            div()
                .flex_1()
                .min_h(px(230.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_lg()
                .bg(rgb(0x0B0D12))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .p_3()
                .child(
                    div()
                        .relative()
                        .w(px(disp_w))
                        .h(px(disp_h))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(if is_dragging { ACCENT } else { 0x313849 }))
                        .shadow_lg()
                        .when_some(app.preview_image.clone(), |d, render_img| {
                            d.child(
                                div()
                                    .size_full()
                                    .rounded_md()
                                    .overflow_hidden()
                                    .child(img(render_img).w(px(disp_w)).h(px(disp_h))),
                            )
                        })
                        // Right edge drag handle (resize width)
                        .child(with_hover_hint(
                            div()
                                .id("drag-handle-right")
                                .absolute()
                                .top_0()
                                .bottom(px(12.0))
                                .right(px(-5.0))
                                .w(px(10.0))
                                .cursor(CursorStyle::ResizeLeftRight)
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(rgb(0x253244)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                        this.start_resize_drag(
                                            ResizeAxis::Right,
                                            ev.position.x.into(),
                                            ev.position.y.into(),
                                            scale,
                                        );
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .w(px(2.0))
                                        .h(px(24.0))
                                        .rounded_full()
                                        .bg(rgb(0x637A96)),
                                ),
                            "Arraste para os lados para ajustar a largura do vídeo ao vivo.",
                            cx,
                        ))
                        // Bottom edge drag handle (resize height)
                        .child(with_hover_hint(
                            div()
                                .id("drag-handle-bottom")
                                .absolute()
                                .left_0()
                                .right(px(12.0))
                                .bottom(px(-5.0))
                                .h(px(10.0))
                                .cursor(CursorStyle::ResizeUpDown)
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(rgb(0x253244)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                        this.start_resize_drag(
                                            ResizeAxis::Bottom,
                                            ev.position.x.into(),
                                            ev.position.y.into(),
                                            scale,
                                        );
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .h(px(2.0))
                                        .w(px(24.0))
                                        .rounded_full()
                                        .bg(rgb(0x637A96)),
                                ),
                            "Arraste para cima ou para baixo para ajustar a altura do vídeo ao vivo.",
                            cx,
                        ))
                        // Bottom-right corner grip
                        .child(with_hover_hint(
                            div()
                                .id("drag-handle-corner")
                                .absolute()
                                .right(px(-6.0))
                                .bottom(px(-6.0))
                                .w(px(13.0))
                                .h(px(13.0))
                                .rounded_sm()
                                .bg(rgb(if is_dragging { ACCENT } else { 0x2A3647 }))
                                .border_1()
                                .border_color(rgb(ACCENT))
                                .cursor(CursorStyle::ResizeUpLeftDownRight)
                                .hover(|s| s.bg(rgb(ACCENT)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                        this.start_resize_drag(
                                            ResizeAxis::Corner,
                                            ev.position.x.into(),
                                            ev.position.y.into(),
                                            scale,
                                        );
                                        cx.notify();
                                    }),
                                ),
                            "Arraste este canto para redimensionar largura e altura do vídeo ao mesmo tempo.",
                            cx,
                        ))
                        .when(is_dragging, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(px(6.0))
                                    .right(px(8.0))
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(rgb(0x131722))
                                    .border_1()
                                    .border_color(rgb(ACCENT))
                                    .text_xs()
                                    .text_color(rgb(TEXT_PRIMARY))
                                    .child(format!("{} × {} px", app.style.width, app.style.height)),
                            )
                        }),
                ),
        )
        // Transport & Scrubbers panel
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_2p5()
                .rounded_lg()
                .bg(rgb(BG_PANEL))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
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
                                .items_center()
                                .gap_1p5()
                                .child(pill_button(
                                    "btn-prev-line",
                                    "◀ Anterior",
                                    false,
                                    "Seleciona a linha anterior da letra (atalho: seta ↑).",
                                    |this, _, _, cx| {
                                        if this.selected_line > 0 {
                                            this.select_line(this.selected_line - 1);
                                            cx.notify();
                                        }
                                    },
                                    cx,
                                ))
                                .child(pill_button(
                                    "btn-play-pause",
                                    if is_playing { "⏸ Pausar" } else { "▶ Reproduzir" },
                                    is_playing,
                                    "Reproduz ou pausa o áudio sincronizado com a prévia em tempo real (atalho: Espaço).",
                                    |this, _, _, cx| {
                                        this.toggle_playback();
                                        cx.notify();
                                    },
                                    cx,
                                ))
                                .child(pill_button(
                                    "btn-next-line",
                                    "Próxima ▶",
                                    false,
                                    "Seleciona a próxima linha da letra (atalho: seta ↓).",
                                    |this, _, _, cx| {
                                        if this.selected_line + 1 < this.lines.len() {
                                            this.select_line(this.selected_line + 1);
                                            cx.notify();
                                        }
                                    },
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(pill_button(
                                    "btn-mode-line",
                                    "Preview Linha",
                                    app.preview_mode == PreviewMode::LineScrub,
                                    "Mostra somente a linha selecionada parada para ajustar cores, fonte e testar a varredura de 0% a 100%.",
                                    |this, _, _, cx| {
                                        this.audio_player.pause();
                                        this.preview_mode = PreviewMode::LineScrub;
                                        this.mark_dirty();
                                        cx.notify();
                                    },
                                    cx,
                                ))
                                .child(pill_button(
                                    "btn-mode-time",
                                    "Timeline",
                                    app.preview_mode == PreviewMode::Timeline,
                                    "Mostra o vídeo exatamente como será exportado no tempo atual da música (incluindo intro e pontos de espera).",
                                    |this, _, _, cx| {
                                        this.preview_mode = PreviewMode::Timeline;
                                        this.mark_dirty();
                                        cx.notify();
                                    },
                                    cx,
                                )),
                        ),
                )
                // Karaoke line sweep scrubber
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(rgb(TEXT_MUTED))
                                        .child("Varredura Karaokê da Linha Atual"),
                                )
                                .child(
                                    div()
                                        .text_color(rgb(ACCENT))
                                        .child(format!("{:.0}%", app.line_progress * 100.0)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .children([0.0_f32, 0.25, 0.5, 0.75, 1.0].into_iter().enumerate().map(|(i, p)| {
                                    let active = (app.line_progress - p).abs() < 0.08
                                        && app.preview_mode == PreviewMode::LineScrub;
                                    pill_button(
                                        ("sweep-preset", i),
                                        format!("{}%", (p * 100.0) as u32),
                                        active,
                                        "Salta o preenchimento karaokê da linha atual para esta porcentagem para inspecionar o visual.",
                                        move |this, _, _, cx| {
                                            this.audio_player.pause();
                                            this.preview_mode = PreviewMode::LineScrub;
                                            this.line_progress = p;
                                            this.mark_dirty();
                                            cx.notify();
                                        },
                                        cx,
                                    )
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .h(px(6.0))
                                        .ml_1()
                                        .rounded_full()
                                        .bg(rgb(TRACK_BG))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(app.line_progress.clamp(0.0, 1.0)))
                                                .bg(rgb(ACCENT))
                                                .rounded_full(),
                                        ),
                                )
                                .child(pill_button(
                                    "sweep-dec",
                                    "−5%",
                                    false,
                                    "Recua 5% na varredura visual da linha atual.",
                                    |this, _, _, cx| {
                                        this.audio_player.pause();
                                        this.preview_mode = PreviewMode::LineScrub;
                                        this.line_progress = (this.line_progress - 0.05).clamp(0.0, 1.0);
                                        this.mark_dirty();
                                        cx.notify();
                                    },
                                    cx,
                                ))
                                .child(pill_button(
                                    "sweep-inc",
                                    "+5%",
                                    false,
                                    "Avança 5% na varredura visual da linha atual.",
                                    |this, _, _, cx| {
                                        this.audio_player.pause();
                                        this.preview_mode = PreviewMode::LineScrub;
                                        this.line_progress = (this.line_progress + 0.05).clamp(0.0, 1.0);
                                        this.mark_dirty();
                                        cx.notify();
                                    },
                                    cx,
                                )),
                        ),
                )
                // Full song timeline bar
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(rgb(TEXT_MUTED))
                                        .child("Linha do Tempo da Música"),
                                )
                                .child(div().text_color(rgb(TEXT_PRIMARY)).child(format!(
                                    "{} / {}",
                                    format_timestamp(app.current_time),
                                    format_timestamp(app.total_duration)
                                ))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(pill_button(
                                    "time-rew",
                                    "−5s",
                                    false,
                                    "Volta 5 segundos na música e atualiza o preview na Timeline.",
                                    |this, _, _, cx| {
                                        let t = (this.current_time - 5.0).max(0.0);
                                        this.current_time = t;
                                        this.preview_mode = PreviewMode::Timeline;
                                        this.audio_player.seek(t);
                                        this.mark_dirty();
                                        cx.notify();
                                    },
                                    cx,
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .h(px(6.0))
                                        .rounded_full()
                                        .bg(rgb(TRACK_BG))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(time_frac))
                                                .bg(rgb(ACCENT))
                                                .rounded_full(),
                                        ),
                                )
                                .child(pill_button(
                                    "time-fwd",
                                    "+5s",
                                    false,
                                    "Avança 5 segundos na música e atualiza o preview na Timeline.",
                                    |this, _, _, cx| {
                                        let t = (this.current_time + 5.0).min(this.total_duration);
                                        this.current_time = t;
                                        this.preview_mode = PreviewMode::Timeline;
                                        this.audio_player.seek(t);
                                        this.mark_dirty();
                                        cx.notify();
                                    },
                                    cx,
                                )),
                        ),
                ),
        )
        // Collapsible Inline Line Editor & Quick Sync
        .child(collapsible_section(
            "sec-line-editor",
            &format!("Editor da Linha #{} & Sync", sel_idx + 1),
            Some(if cur_manual {
                "🔒 Sync Manual".to_string()
            } else {
                "Sync Auto".to_string()
            }),
            line_editor_open,
            "Abre ou recolhe o editor da linha selecionada (texto, tradução e tempos de sync — salva automaticamente a cada tecla).",
            |this, _, _, cx| {
                this.panels.line_editor = !this.panels.line_editor;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(pill_button(
                                        "btn-add-line",
                                        "+ Nova Linha",
                                        false,
                                        "Insere uma nova linha de letra logo abaixo da linha selecionada.",
                                        |this, _, _, cx| {
                                            this.commit_edit();
                                            let base_t = this
                                                .lines
                                                .get(this.selected_line)
                                                .map(|l| l.sing_end + 0.5)
                                                .unwrap_or(1.0);
                                            let new_id = this.lines.len();
                                            let insert_at =
                                                (this.selected_line + 1).min(this.lines.len());
                                            this.lines.insert(
                                                insert_at,
                                                LyricLine {
                                                    id: new_id,
                                                    lrc_start: base_t,
                                                    sing_start: base_t,
                                                    sing_end: base_t + 3.5,
                                                    display_start: (base_t - 0.3).max(0.0),
                                                    display_end: base_t + 4.0,
                                                    top_text: "Nova linha".to_string(),
                                                    bottom_text: "Nova tradução".to_string(),
                                                    word_spans: Vec::new(),
                                                    manual_sync: true,
                                                    progress_lut: Vec::new(),
                                                },
                                            );
                                            for (i, l) in this.lines.iter_mut().enumerate() {
                                                l.id = i;
                                            }
                                            this.selected_line = insert_at;
                                            this.renderer.clear_cache();
                                            this.mark_dirty();
                                            cx.notify();
                                        },
                                        cx,
                                    ))
                                    .child(with_hover_hint(
                                        div()
                                            .id("btn-del-line")
                                            .px_2()
                                            .py_1()
                                            .rounded_md()
                                            .text_xs()
                                            .cursor_pointer()
                                            .border_1()
                                            .border_color(rgb(DANGER))
                                            .bg(rgb(DANGER_BG))
                                            .text_color(rgb(0xE8B2BA))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.commit_edit();
                                                if this.lines.len() > 1
                                                    && this.selected_line < this.lines.len()
                                                {
                                                    this.lines.remove(this.selected_line);
                                                    for (i, l) in
                                                        this.lines.iter_mut().enumerate()
                                                    {
                                                        l.id = i;
                                                    }
                                                    this.selected_line = this
                                                        .selected_line
                                                        .min(this.lines.len() - 1);
                                                    this.renderer.clear_cache();
                                                    this.mark_dirty();
                                                    cx.notify();
                                                }
                                            }))
                                            .child("Remover"),
                                        "Remove a linha atualmente selecionada da letra.",
                                        cx,
                                    )),
                            )
                            .when(cur_manual, |d| {
                                d.child(pill_button(
                                    "btn-unlock-line",
                                    "🔓 Voltar para Auto",
                                    false,
                                    "Esta linha tem sync manual protegido (não é sobrescrita). Clique para destravar e recalcular automaticamente.",
                                    |this, _, _, cx| {
                                        this.unlock_selected_line_sync();
                                        cx.notify();
                                    },
                                    cx,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(editable_box(
                                "edit-line-top",
                                "Texto Principal (Topo / Romaji)",
                                top_val,
                                top_ed,
                                "Clique e digite para alterar o texto cantado (salva ao vivo a cada tecla; Esc desfaz).",
                                |this, _, _, cx| {
                                    this.begin_edit(EditField::LineTop);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(editable_box(
                                "edit-line-bot",
                                "Tradução (Base)",
                                bot_val,
                                bot_ed,
                                "Clique e digite para alterar a tradução exibida abaixo (salva ao vivo a cada tecla; Esc desfaz).",
                                |this, _, _, cx| {
                                    this.begin_edit(EditField::LineBottom);
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(editable_box(
                                "edit-lrc-start",
                                "LRC Início (s)",
                                lrc_s_val,
                                lrc_s_ed,
                                "Momento em que a linha entra no LRC (aceita 12.50, 12,50 ou 01:12.50). Salva imediatamente e desloca a linha mantendo a duração.",
                                |this, _, _, cx| {
                                    this.begin_edit(EditField::LineStart);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(editable_box(
                                "edit-sing-start",
                                "Voz Início (s)",
                                sing_s_val,
                                sing_s_ed,
                                "Segundo exato em que o preenchimento karaokê começa (aceita ponto, vírgula ou mm:ss.xx). Persiste na hora e trava contra sobrescrita.",
                                |this, _, _, cx| {
                                    this.begin_edit(EditField::LineSingStart);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(editable_box(
                                "edit-sing-end",
                                "Voz Fim (s)",
                                sing_e_val,
                                sing_e_ed,
                                "Segundo exato em que o preenchimento karaokê termina (100%). Persiste na hora e trava contra sobrescrita.",
                                |this, _, _, cx| {
                                    this.begin_edit(EditField::LineSingEnd);
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    // Quick one-click sync buttons (immediate persistence!)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(TEXT_MUTED))
                                    .pr_1()
                                    .child("Ajuste rápido:"),
                            )
                            .child(pill_button(
                                "nudge-start-dec",
                                "Início −0.1s",
                                false,
                                "Adianta em 0.1s o início da linha atual e persiste imediatamente.",
                                |this, _, _, cx| {
                                    this.nudge_selected_sing_start(-0.1);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(pill_button(
                                "nudge-start-inc",
                                "Início +0.1s",
                                false,
                                "Atrasa em 0.1s o início da linha atual e persiste imediatamente.",
                                |this, _, _, cx| {
                                    this.nudge_selected_sing_start(0.1);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(pill_button(
                                "snap-start-now",
                                "⏱ Início Aqui",
                                false,
                                "Define o início desta linha para o instante exato em que a música está agora (ótimo para sincronizar ouvindo!).",
                                |this, _, _, cx| {
                                    this.snap_selected_start_to_now();
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(pill_button(
                                "nudge-end-dec",
                                "Fim −0.1s",
                                false,
                                "Encurta em 0.1s o fim do preenchimento karaokê desta linha e salva imediatamente.",
                                |this, _, _, cx| {
                                    this.nudge_selected_sing_end(-0.1);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(pill_button(
                                "nudge-end-inc",
                                "Fim +0.1s",
                                false,
                                "Estende em 0.1s o fim do preenchimento karaokê desta linha e salva imediatamente.",
                                |this, _, _, cx| {
                                    this.nudge_selected_sing_end(0.1);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(pill_button(
                                "snap-end-now",
                                "⏱ Fim Aqui",
                                false,
                                "Define o fim do preenchimento desta linha para o instante exato em que a música está agora.",
                                |this, _, _, cx| {
                                    this.snap_selected_end_to_now();
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(pill_button(
                                "stage-open-tap-popup",
                                "🎹 Cravar Sílabas",
                                app.tap_session.is_some(),
                                "Abre o popup Manual-Tap para cravar cada sílaba desta linha apertando a barra de espaço no ritmo da música.",
                                |this, _, _, cx| {
                                    this.open_tap_popup();
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    .into_any_element()
            },
            cx,
        ))
}
