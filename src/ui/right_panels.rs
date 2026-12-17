use crate::llm::{AiTask, ModelPreset, TargetLang};
use crate::lrc::format_timestamp;
use crate::providers::LrcProviderChoice;
use crate::ui::state::{EditField, StudioApp};
use crate::ui::widgets::{
    editable_box, pill_button, rail_icon_button, with_hover_hint, ACCENT, BG_CARD, BG_PANEL,
    BORDER_SUBTLE, CARD_HOVER, DANGER, DANGER_BG, SUCCESS, TEXT_MUTED, TEXT_PRIMARY, TRACK_BG,
};
use gpui::{div, prelude::*, px, rgb, AnyElement, Context, IntoElement};

/// Dedicated Right Column hosting the completely separated Top-Right (Online Lyrics)
/// and Bottom-Right (Local AI) panels. Only shown when at least one of the two is open.
pub fn render_right_panels(app: &StudioApp, cx: &mut Context<StudioApp>) -> impl IntoElement {
    let top_open = app.panels.top_right_lyrics;
    let bot_open = app.panels.bottom_right_ai;

    div()
        .w(px(300.0))
        .h_full()
        .flex()
        .flex_col()
        .bg(rgb(BG_PANEL))
        .border_l_1()
        .border_color(rgb(BORDER_SUBTLE))
        // TOP-RIGHT PANEL: Download de Letras Online
        .when(top_open, |d| d.child(render_top_right_lyrics_panel(app, cx)))
        // Clean horizontal divider when BOTH panels are visible
        .when(top_open && bot_open, |d| {
            d.child(div().w_full().h(px(1.0)).bg(rgb(BORDER_SUBTLE)))
        })
        // BOTTOM-RIGHT PANEL: IA Local (Romaji & Tradução)
        .when(bot_open, |d| d.child(render_bottom_right_ai_panel(app, cx)))
}

/// Minimal 48px Far-Right Secondary Rail (only the 2 rare one-shot utilities):
/// - Top-Right (`🔍`): Baixar Letras Online
/// - Bottom-Right (`✦`): IA Local (Romaji & Tradução)
pub fn render_right_rail(app: &StudioApp, cx: &mut Context<StudioApp>) -> impl IntoElement {
    let top_open = app.panels.top_right_lyrics;
    let bot_open = app.panels.bottom_right_ai;
    let model_ok = app.selected_model_installed();
    let res_badge = if !app.search_results.is_empty() {
        Some(app.search_results.len().to_string())
    } else {
        None
    };

    div()
        .w(px(48.0))
        .h_full()
        .py_2()
        .bg(rgb(0x12151C))
        .border_l_1()
        .border_color(rgb(BORDER_SUBTLE))
        .flex()
        .flex_col()
        .items_center()
        .justify_between()
        // TOP-RIGHT: Rare Lyrics Download utility
        .child(rail_icon_button(
            "rail-top-right-lyrics",
            "🔍",
            res_badge,
            top_open,
            None,
            false,
            "Painel Superior Direito: Baixar Letras Online (LRCLIB, NetEase e KuGou). Clique para revelar ou minimizar.",
            |this, _, _, cx| {
                this.panels.top_right_lyrics = !this.panels.top_right_lyrics;
                cx.notify();
            },
            cx,
        ))
        // BOTTOM-RIGHT: Rare Local AI utility
        .child(rail_icon_button(
            "rail-bottom-right-ai",
            "✦",
            None,
            bot_open,
            if model_ok { Some(SUCCESS) } else { None },
            false,
            "Painel Inferior Direito: IA Local GGUF para Romaji e Tradução offline (libera VRAM após concluir). Clique para revelar ou minimizar.",
            |this, _, _, cx| {
                this.panels.bottom_right_ai = !this.panels.bottom_right_ai;
                cx.notify();
            },
            cx,
        ))
}

fn render_top_right_lyrics_panel(app: &StudioApp, cx: &mut Context<StudioApp>) -> AnyElement {
    let q_val = if app.active_field == Some(EditField::SearchQuery) {
        app.edit_buffer.clone()
    } else {
        app.search_query.clone()
    };
    let searching = app.search_job.is_some();
    let count_badge = if searching {
        "Buscando...".to_string()
    } else if !app.search_results.is_empty() {
        format!("{} res.", app.search_results.len())
    } else {
        "Online".to_string()
    };

    let mut result_cards = Vec::new();
    for (idx, item) in app.search_results.iter().take(15).enumerate() {
        let dur_str = item
            .duration_sec
            .map(format_timestamp)
            .unwrap_or_else(|| "--:--".into());
        let has_roma = item.romaji_lrc.is_some();
        let meta_line = format!(
            "{} · {} · {}",
            item.provider,
            item.kind.badge(),
            dur_str
        );
        result_cards.push(
            div()
                .p_2()
                .rounded_md()
                .bg(rgb(BG_CARD))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT_PRIMARY))
                        .truncate()
                        .child(format!("{} — {}", item.title, item.artist)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(div().text_xs().text_color(rgb(ACCENT)).truncate().child(meta_line))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(pill_button(
                                    ("apply-lrc", idx),
                                    "Aplicar",
                                    false,
                                    "Carrega esta letra sincronizada no projeto atual substituindo as linhas da esquerda.",
                                    move |this, _, _, cx| {
                                        this.apply_search_result(idx, false);
                                        cx.notify();
                                    },
                                    cx,
                                ))
                                .when(has_roma, |d| {
                                    d.child(pill_button(
                                        ("apply-roma", idx),
                                        "Romaji",
                                        false,
                                        "Carrega diretamente a faixa em Romaji (romanizada) fornecida pelo NetEase.",
                                        move |this, _, _, cx| {
                                            this.apply_search_result(idx, true);
                                            cx.notify();
                                        },
                                        cx,
                                    ))
                                }),
                        ),
                ),
        );
    }

    let header = with_hover_hint(
        div()
            .id("panel-hdr-top-right")
            .px_3()
            .py_2()
            .bg(rgb(0x181C25))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_between()
            .hover(|s| s.bg(rgb(CARD_HOVER)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.panels.top_right_lyrics = false;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(div().text_xs().text_color(rgb(ACCENT)).child("🔍"))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(TEXT_PRIMARY))
                            .child("Baixar Letras Online"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(div().text_xs().text_color(rgb(TEXT_MUTED)).child(count_badge))
                    .child(div().text_xs().text_color(rgb(TEXT_MUTED)).child("▸")),
            ),
        "Clique no cabeçalho para minimizar o painel de Baixar Letras de volta ao ícone de 48px.",
        cx,
    );

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(header)
        .child(
            div()
                .id("top-right-lyrics-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_2p5()
                .flex()
                .flex_col()
                .gap_2()
                .child(editable_box(
                    "edit-search-q",
                    "Música / Artista",
                    q_val,
                    app.active_field == Some(EditField::SearchQuery),
                    "Clique para digitar o nome da música ou artista e pressione Enter para buscar. Ao abrir um áudio, este campo é preenchido automaticamente.",
                    |this, _, _, cx| {
                        this.begin_edit(EditField::SearchQuery);
                        cx.notify();
                    },
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .children(LrcProviderChoice::ALL.iter().map(|&prov| {
                            let phint = match prov {
                                LrcProviderChoice::All => "Busca em todos os provedores simultaneamente (LRCLIB, NetEase e KuGou).",
                                LrcProviderChoice::LrcLib => "LRCLIB: excelente para músicas ocidentais, trilhas sonoras e letras sincronizadas limpas.",
                                LrcProviderChoice::NetEase => "NetEase: ótimo para músicas japonesas/anime e frequentemente traz Romaji pronto.",
                                LrcProviderChoice::KuGou => "KuGou: catálogo amplo de músicas asiáticas e internacionais sincronizadas.",
                            };
                            pill_button(
                                ("prov", prov as usize),
                                prov.label(),
                                app.search_provider == prov,
                                phint,
                                move |this, _, _, cx| {
                                    this.search_provider = prov;
                                    cx.notify();
                                },
                                cx,
                            )
                        }))
                        .child(pill_button(
                            "btn-do-search",
                            if searching { "Buscando..." } else { "Buscar" },
                            !searching,
                            "Inicia a busca online nos provedores selecionados e lista as letras sincronizadas encontradas.",
                            |this, _, _, cx| {
                                this.start_lrc_search();
                                cx.notify();
                            },
                            cx,
                        )),
                )
                .when(result_cards.is_empty() && !searching, |d| {
                    d.child(
                        div()
                            .p_2()
                            .rounded_md()
                            .bg(rgb(0x13161D))
                            .border_1()
                            .border_color(rgb(0x222733))
                            .text_xs()
                            .text_color(rgb(TEXT_MUTED))
                            .child("Digite o nome da música acima (ou abra um áudio para preencher sozinho) e clique em Buscar."),
                    )
                })
                .when(!result_cards.is_empty(), |d| {
                    d.child(div().flex().flex_col().gap_1p5().children(result_cards))
                }),
        )
        .into_any_element()
}

fn render_bottom_right_ai_panel(app: &StudioApp, cx: &mut Context<StudioApp>) -> AnyElement {
    let model_ok = app.selected_model_installed();
    let runtime_ok = app.runtime_installed();
    let downloading = app.download_job.is_some();
    let ai_running = app.ai_job.is_some();

    let status_badge = if ai_running {
        "Rodando...".to_string()
    } else if model_ok {
        "Pronto".to_string()
    } else {
        "Sob demanda".to_string()
    };

    let header = with_hover_hint(
        div()
            .id("panel-hdr-bottom-right")
            .px_3()
            .py_2()
            .bg(rgb(0x181C25))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_between()
            .hover(|s| s.bg(rgb(CARD_HOVER)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.panels.bottom_right_ai = false;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(div().text_xs().text_color(rgb(ACCENT)).child("✦"))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(TEXT_PRIMARY))
                            .child("IA Local (Romaji & Tradução)"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(if model_ok { SUCCESS } else { TEXT_MUTED }))
                            .child(status_badge),
                    )
                    .child(div().text_xs().text_color(rgb(TEXT_MUTED)).child("▸")),
            ),
        "Clique no cabeçalho para minimizar o painel de IA Local de volta ao ícone de 48px.",
        cx,
    );

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(header)
        .child(
            div()
                .id("bottom-right-ai-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_2p5()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .children(ModelPreset::ALL.iter().map(|&mp| {
                            let mhint = match mp {
                                ModelPreset::Qwen35_4B => "Qwen3.5-4B (Recomendado): melhor equilíbrio entre precisão em japonês/romaji e tradução natural (~2.7 GB).",
                                ModelPreset::Qwen35_2B => "Qwen3.5-2B: mais leve e rápido (~1.4 GB), ideal para PCs com pouca memória.",
                                ModelPreset::Gemma4_E2B => "Gemma-4-E2B: alternativa compacta do Google (~1.9 GB) com boa tradução multilíngue.",
                            };
                            pill_button(
                                ("ai-model", mp as usize),
                                mp.short_label(),
                                app.ai_model == mp,
                                mhint,
                                move |this, _, _, cx| {
                                    this.ai_model = mp;
                                    cx.notify();
                                },
                                cx,
                            )
                        })),
                )
                .child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(rgb(BG_CARD))
                        .border_1()
                        .border_color(rgb(BORDER_SUBTLE))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(TEXT_PRIMARY))
                                .child(app.ai_model.detail_label()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(if model_ok { SUCCESS } else { TEXT_MUTED }))
                                .child(if model_ok {
                                    "✓ Modelo instalado localmente"
                                } else {
                                    "• Modelo ainda não baixado"
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(if runtime_ok { SUCCESS } else { TEXT_MUTED }))
                                .child(if runtime_ok {
                                    "✓ Runtime llama-server (Vulkan) pronto"
                                } else {
                                    "• Runtime Vulkan será baixado (~29 MB)"
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1()
                                .pt_1()
                                .when(!model_ok && !downloading, |d| {
                                    d.child(pill_button(
                                        "btn-dl-model",
                                        "Baixar Modelo",
                                        true,
                                        "Baixa o arquivo GGUF do modelo selecionado para sua pasta local de dados (executado 100% offline depois).",
                                        |this, _, _, cx| {
                                            this.start_model_download();
                                            cx.notify();
                                        },
                                        cx,
                                    ))
                                })
                                .when(!runtime_ok && !downloading, |d| {
                                    d.child(pill_button(
                                        "btn-dl-runtime",
                                        "Baixar Runtime",
                                        false,
                                        "Baixa o executável llama-server com aceleração Vulkan (~29 MB) necessário para rodar a IA local.",
                                        |this, _, _, cx| {
                                            this.start_runtime_download();
                                            cx.notify();
                                        },
                                        cx,
                                    ))
                                })
                                .when(model_ok && !downloading, |d| {
                                    d.child(with_hover_hint(
                                        div()
                                            .id("btn-rm-model")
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
                                                this.remove_selected_model();
                                                cx.notify();
                                            }))
                                            .child("Remover Modelo"),
                                        "Apaga o arquivo GGUF deste modelo do disco para liberar espaço.",
                                        cx,
                                    ))
                                }),
                        ),
                )
                .when_some(app.download_job.as_ref(), |d, job| {
                    let frac = job.progress.fraction();
                    let summary = job.progress.summary();
                    let lbl = job.label.clone();
                    d.child(
                        div()
                            .p_2()
                            .rounded_md()
                            .bg(rgb(BG_CARD))
                            .border_1()
                            .border_color(rgb(ACCENT))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .text_xs()
                                    .text_color(rgb(TEXT_PRIMARY))
                                    .child(lbl)
                                    .child(summary),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(5.0))
                                    .rounded_full()
                                    .bg(rgb(TRACK_BG))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative(frac))
                                            .bg(rgb(ACCENT))
                                            .rounded_full(),
                                    ),
                            )
                            .child(pill_button(
                                "btn-cancel-dl",
                                "Cancelar Download",
                                false,
                                "Interrompe o download em andamento imediatamente.",
                                |this, _, _, cx| {
                                    if let Some(ref j) = this.download_job {
                                        j.progress
                                            .cancelled
                                            .store(true, std::sync::atomic::Ordering::Relaxed);
                                    }
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .children(AiTask::ALL.iter().map(|&t| {
                            let thint = match t {
                                AiTask::RomajiAndTranslate => "Gera Romaji cantável na linha superior e tradução natural na linha inferior preservando todos os timestamps.",
                                AiTask::TranslateOnly => "Mantém o texto original em cima e gera apenas a tradução na linha inferior.",
                                AiTask::RomajiOnly => "Converte japonês/kanji em Romaji cantável na linha superior sem alterar a tradução.",
                            };
                            pill_button(
                                ("ai-task", t as usize),
                                t.label(),
                                app.ai_task == t,
                                thint,
                                move |this, _, _, cx| {
                                    this.ai_task = t;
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
                        .justify_between()
                        .child(div().text_xs().text_color(rgb(TEXT_MUTED)).child("Idioma"))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .children(TargetLang::ALL.iter().map(|&lg| {
                                    pill_button(
                                        ("ai-lang", lg as usize),
                                        lg.label(),
                                        app.ai_lang == lg,
                                        "Escolhe o idioma de destino para a tradução gerada pela IA local.",
                                        move |this, _, _, cx| {
                                            this.ai_lang = lg;
                                            cx.notify();
                                        },
                                        cx,
                                    )
                                })),
                        ),
                )
                .when(ai_running, |d| {
                    d.child(
                        div()
                            .p_2()
                            .rounded_md()
                            .bg(rgb(BG_CARD))
                            .border_1()
                            .border_color(rgb(ACCENT))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(TEXT_PRIMARY))
                                    .child("Processando letra com IA local (thinking off)..."),
                            )
                            .child(pill_button(
                                "btn-cancel-ai",
                                "Cancelar IA",
                                false,
                                "Encerra o processo da IA imediatamente e libera a VRAM/RAM.",
                                |this, _, _, cx| {
                                    this.cancel_ai_job();
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                })
                .when(!ai_running, |d| {
                    d.child(with_hover_hint(
                        div()
                            .id("btn-run-ai")
                            .w_full()
                            .py_2()
                            .rounded_md()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(rgb(if model_ok { ACCENT } else { 0x303746 }))
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(if model_ok { 0x0B0F17 } else { TEXT_MUTED }))
                            .hover(|s| s.bg(rgb(if model_ok { 0x82AFD6 } else { 0x353D4D })))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.start_ai_processing();
                                cx.notify();
                            }))
                            .child("Processar Letra com IA (libera VRAM)"),
                        "Inicia o modelo local em modo one-shot (sem pensar demais), processa todas as linhas e fecha o processo automaticamente ao concluir para liberar 100% da memória.",
                        cx,
                    ))
                }),
        )
        .into_any_element()
}
