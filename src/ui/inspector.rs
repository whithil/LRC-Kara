use crate::model::{CanvasPreset, ExportFormat, HairlineStyle, PalettePreset, SyncMode};
use crate::ui::state::{ColorSlot, EditField, StudioApp};
use crate::ui::widgets::{
    collapsible_section, editable_box, pill_button, step_control, with_hover_hint, ACCENT,
    ACCENT_SOFT, BG_CARD, BORDER_SUBTLE, CARD_HOVER, DANGER, DANGER_BG, TEXT_MUTED, TEXT_PRIMARY,
    TRACK_BG,
};
use gpui::{div, prelude::*, px, rgb, AnyElement, Context};

pub fn render_palette_tab(app: &StudioApp, cx: &mut Context<StudioApp>) -> AnyElement {
    let slot = app.selected_color_slot;
    let cur_col = app.get_color(slot);
    let hex_val = if app.active_field == Some(EditField::ColorHex) {
        app.edit_buffer.clone()
    } else {
        cur_col.to_hex()
    };

    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(collapsible_section(
            "sec-pal-presets",
            "Presets de Paleta",
            Some(app.style.preset.label().to_string()),
            app.panels.palette_presets,
            "Temas de cor prontos e harmônicos para o karaokê. Clique para recolher ou expandir.",
            |this, _, _, cx| {
                this.panels.palette_presets = !this.panels.palette_presets;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .children(PalettePreset::ALL.iter().map(|&p| {
                        let active = app.style.preset == p;
                        with_hover_hint(
                            div()
                                .id(("preset", p as usize))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .border_1()
                                .border_color(rgb(if active { ACCENT } else { BORDER_SUBTLE }))
                                .bg(rgb(if active { ACCENT_SOFT } else { BG_CARD }))
                                .hover(|s| s.bg(rgb(CARD_HOVER)))
                                .text_xs()
                                .text_color(rgb(TEXT_PRIMARY))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.apply_preset(p);
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .w(px(9.0))
                                        .h(px(9.0))
                                        .rounded_full()
                                        .bg(rgb(p.swatch_rgb())),
                                )
                                .child(p.label()),
                            "Aplica este tema completo de cores (gradiente cantado, não cantado, brilho, contorno e divisória).",
                            cx,
                        )
                    }))
                    .into_any_element()
            },
            cx,
        ))
        .child(collapsible_section(
            "sec-pal-custom",
            "Cor por Elemento (RGB / Hex)",
            Some(slot.label().to_string()),
            app.panels.palette_custom,
            "Personalize cada cor individualmente usando código hexadecimal (#RRGGBB) ou canais R/G/B.",
            |this, _, _, cx| {
                this.panels.palette_custom = !this.panels.palette_custom;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .children(ColorSlot::ALL.iter().map(|&cs| {
                                let c = app.get_color(cs);
                                let active = slot == cs;
                                with_hover_hint(
                                    div()
                                        .id(("cslot", cs as usize))
                                        .px_2()
                                        .py_1()
                                        .rounded_sm()
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .border_1()
                                        .border_color(rgb(if active { ACCENT } else { BORDER_SUBTLE }))
                                        .bg(rgb(if active { ACCENT_SOFT } else { BG_CARD }))
                                        .text_xs()
                                        .text_color(rgb(TEXT_PRIMARY))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.selected_color_slot = cs;
                                            if this.active_field == Some(EditField::ColorHex) {
                                                this.edit_buffer = this.get_color(cs).to_hex();
                                            }
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .w(px(9.0))
                                                .h(px(9.0))
                                                .rounded_sm()
                                                .border_1()
                                                .border_color(rgb(0x454E61))
                                                .bg(rgb(c.to_u32_rgb())),
                                        )
                                        .child(cs.label()),
                                    "Seleciona qual elemento visual do karaokê terá sua cor editada abaixo.",
                                    cx,
                                )
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap_2()
                            .pt_1()
                            .child(
                                div()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(rgb(BORDER_SUBTLE))
                                    .bg(rgb(cur_col.to_u32_rgb())),
                            )
                            .child(editable_box(
                                "edit-color-hex",
                                &format!("Hex ({})", slot.label()),
                                hex_val,
                                app.active_field == Some(EditField::ColorHex),
                                "Digite um código hexadecimal como #4DB8FF ou #FFAA00 para trocar a cor ao vivo.",
                                |this, _, _, cx| {
                                    this.begin_edit(EditField::ColorHex);
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    .child(step_control(
                        "col-r",
                        "Vermelho (R)",
                        format!("{}", cur_col.r),
                        cur_col.r as f32 / 255.0,
                        "Ajusta o componente vermelho (0–255) da cor selecionada.",
                        move |this, _, _, cx| {
                            let mut c = this.get_color(slot);
                            c.r = c.r.saturating_sub(12);
                            this.set_color(slot, c);
                            cx.notify();
                        },
                        move |this, _, _, cx| {
                            let mut c = this.get_color(slot);
                            c.r = c.r.saturating_add(12);
                            this.set_color(slot, c);
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "col-g",
                        "Verde (G)",
                        format!("{}", cur_col.g),
                        cur_col.g as f32 / 255.0,
                        "Ajusta o componente verde (0–255) da cor selecionada.",
                        move |this, _, _, cx| {
                            let mut c = this.get_color(slot);
                            c.g = c.g.saturating_sub(12);
                            this.set_color(slot, c);
                            cx.notify();
                        },
                        move |this, _, _, cx| {
                            let mut c = this.get_color(slot);
                            c.g = c.g.saturating_add(12);
                            this.set_color(slot, c);
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "col-b",
                        "Azul (B)",
                        format!("{}", cur_col.b),
                        cur_col.b as f32 / 255.0,
                        "Ajusta o componente azul (0–255) da cor selecionada.",
                        move |this, _, _, cx| {
                            let mut c = this.get_color(slot);
                            c.b = c.b.saturating_sub(12);
                            this.set_color(slot, c);
                            cx.notify();
                        },
                        move |this, _, _, cx| {
                            let mut c = this.get_color(slot);
                            c.b = c.b.saturating_add(12);
                            this.set_color(slot, c);
                            cx.notify();
                        },
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        ))
        .child(collapsible_section(
            "sec-pal-fx",
            "Glow, Contorno e Sombra",
            None,
            app.panels.palette_effects,
            "Ajusta o brilho neon (glow), espessura da borda e sombra projetada para melhorar leitura sobre qualquer vídeo.",
            |this, _, _, cx| {
                this.panels.palette_effects = !this.panels.palette_effects;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(step_control(
                        "glow-a",
                        "Intensidade do Glow",
                        format!("{:.0}%", app.style.glow_alpha * 100.0),
                        app.style.glow_alpha,
                        "Controla quão forte é o brilho luminoso atrás do texto cantado.",
                        |this, _, _, cx| {
                            this.style.glow_alpha = (this.style.glow_alpha - 0.08).clamp(0.0, 1.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.glow_alpha = (this.style.glow_alpha + 0.08).clamp(0.0, 1.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "glow-b",
                        "Raio do Glow",
                        format!("{:.1} px", app.style.glow_blur),
                        app.style.glow_blur / 12.0,
                        "Define o quão espalhado (suave) fica o brilho ao redor das letras.",
                        |this, _, _, cx| {
                            this.style.glow_blur = (this.style.glow_blur - 0.5).clamp(0.5, 12.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.glow_blur = (this.style.glow_blur + 0.5).clamp(0.5, 12.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "stroke-w",
                        "Largura do Contorno",
                        format!("{:.1} px", app.style.stroke_width),
                        app.style.stroke_width / 8.0,
                        "Espessura da borda escura ao redor das letras — aumenta a legibilidade sobre cenas claras.",
                        |this, _, _, cx| {
                            this.style.stroke_width = (this.style.stroke_width - 0.3).clamp(0.0, 8.0);
                            this.style.trans_stroke_width = (this.style.stroke_width * 0.76).clamp(0.0, 6.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.stroke_width = (this.style.stroke_width + 0.3).clamp(0.0, 8.0);
                            this.style.trans_stroke_width = (this.style.stroke_width * 0.76).clamp(0.0, 6.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "shadow-a",
                        "Opacidade da Sombra",
                        format!("{:.0}%", app.style.shadow_alpha * 100.0),
                        app.style.shadow_alpha,
                        "Controla a força da sombra suave projetada atrás do texto.",
                        |this, _, _, cx| {
                            this.style.shadow_alpha = (this.style.shadow_alpha - 0.08).clamp(0.0, 1.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.shadow_alpha = (this.style.shadow_alpha + 0.08).clamp(0.0, 1.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        ))
        .into_any_element()
}

pub fn render_typography_tab(app: &StudioApp, cx: &mut Context<StudioApp>) -> AnyElement {
    let cur_font = app.style.font_family.clone();
    let w_val = if app.active_field == Some(EditField::CanvasWidth) {
        app.edit_buffer.clone()
    } else {
        app.style.width.to_string()
    };
    let h_val = if app.active_field == Some(EditField::CanvasHeight) {
        app.edit_buffer.clone()
    } else {
        app.style.height.to_string()
    };

    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(collapsible_section(
            "sec-typo-canvas",
            "Orientação e Resolução",
            Some(format!("{}×{}", app.style.width, app.style.height)),
            app.panels.typo_canvas,
            "Define o tamanho final do vídeo transparente (Horizontal, Vertical Mobile ou Personalizado).",
            |this, _, _, cx| {
                this.panels.typo_canvas = !this.panels.typo_canvas;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .children(CanvasPreset::ALL.iter().map(|&cp| {
                                pill_button(
                                    ("insp-preset", cp as usize),
                                    cp.label(),
                                    app.style.canvas_preset == cp,
                                    "Alterna rapidamente entre Horizontal (850×120), Vertical Mobile (480×850) ou Custom.",
                                    move |this, _, _, cx| {
                                        this.set_canvas_preset(cp);
                                        cx.notify();
                                    },
                                    cx,
                                )
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(editable_box(
                                "insp-edit-w",
                                "Largura (px)",
                                w_val,
                                app.active_field == Some(EditField::CanvasWidth),
                                "Digite a largura do vídeo em pixels (mínimo 240, ajustado para par).",
                                |this, _, _, cx| {
                                    this.begin_edit(EditField::CanvasWidth);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(editable_box(
                                "insp-edit-h",
                                "Altura (px)",
                                h_val,
                                app.active_field == Some(EditField::CanvasHeight),
                                "Digite a altura do vídeo em pixels (mínimo 80, ajustado para par).",
                                |this, _, _, cx| {
                                    this.begin_edit(EditField::CanvasHeight);
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    .child(pill_button(
                        "tog-responsive",
                        if app.style.responsive_layout {
                            "✓ Layout Responsivo Automático"
                        } else {
                            "✗ Layout Manual (usar posições Y)"
                        },
                        app.style.responsive_layout,
                        "Quando ativado, quebra frases longas em múltiplas linhas e ajusta a escala para nunca cortar o texto em nenhum tamanho de tela.",
                        |this, _, _, cx| {
                            this.style.responsive_layout = !this.style.responsive_layout;
                            this.renderer.clear_cache();
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        ))
        .child(collapsible_section(
            "sec-typo-font",
            "Fonte e Tamanhos",
            Some(cur_font.clone()),
            app.panels.typo_font,
            "Escolha a fonte instalada no sistema, tamanhos das linhas, peso e espaçamento entre letras.",
            |this, _, _, cx| {
                this.panels.typo_font = !this.panels.typo_font;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .p_1p5()
                            .rounded_md()
                            .bg(rgb(BG_CARD))
                            .border_1()
                            .border_color(rgb(BORDER_SUBTLE))
                            .child(pill_button(
                                "font-prev",
                                "◀",
                                false,
                                "Muda para a fonte anterior instalada no seu sistema.",
                                |this, _, _, cx| {
                                    if !this.system_fonts.is_empty() {
                                        let pos = this
                                            .system_fonts
                                            .iter()
                                            .position(|f| f == &this.style.font_family)
                                            .unwrap_or(0);
                                        let next = if pos == 0 {
                                            this.system_fonts.len() - 1
                                        } else {
                                            pos - 1
                                        };
                                        this.style.font_family = this.system_fonts[next].clone();
                                        this.mark_dirty();
                                        cx.notify();
                                    }
                                },
                                cx,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(rgb(TEXT_PRIMARY))
                                    .truncate()
                                    .px_1()
                                    .child(cur_font),
                            )
                            .child(pill_button(
                                "font-next",
                                "▶",
                                false,
                                "Muda para a próxima fonte instalada no seu sistema.",
                                |this, _, _, cx| {
                                    if !this.system_fonts.is_empty() {
                                        let pos = this
                                            .system_fonts
                                            .iter()
                                            .position(|f| f == &this.style.font_family)
                                            .unwrap_or(0);
                                        let next = (pos + 1) % this.system_fonts.len();
                                        this.style.font_family = this.system_fonts[next].clone();
                                        this.mark_dirty();
                                        cx.notify();
                                    }
                                },
                                cx,
                            )),
                    )
                    .child(step_control(
                        "top-sz",
                        "Tamanho Principal (Topo)",
                        format!("{:.1} px", app.style.top_font_size),
                        (app.style.top_font_size - 14.0) / 40.0,
                        "Tamanho da fonte da letra principal (romaji/cantada).",
                        |this, _, _, cx| {
                            this.style.top_font_size =
                                (this.style.top_font_size - 1.5).clamp(14.0, 56.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.top_font_size =
                                (this.style.top_font_size + 1.5).clamp(14.0, 56.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "bot-sz",
                        "Tamanho Tradução (Base)",
                        format!("{:.1} px", app.style.bottom_font_size),
                        (app.style.bottom_font_size - 10.0) / 30.0,
                        "Tamanho da fonte da linha de tradução exibida abaixo.",
                        |this, _, _, cx| {
                            this.style.bottom_font_size =
                                (this.style.bottom_font_size - 1.0).clamp(10.0, 40.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.bottom_font_size =
                                (this.style.bottom_font_size + 1.0).clamp(10.0, 40.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "top-wt",
                        "Peso da Fonte (Topo)",
                        format!("{}", app.style.top_weight),
                        (app.style.top_weight as f32 - 300.0) / 600.0,
                        "Espessura da fonte principal (400 = Normal, 700 = Negrito, 900 = Extra-Negrito).",
                        |this, _, _, cx| {
                            this.style.top_weight =
                                this.style.top_weight.saturating_sub(100).max(300);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.top_weight = (this.style.top_weight + 100).min(900);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "lspace",
                        "Espaçamento entre Letras",
                        format!("{:.1} px", app.style.letter_spacing),
                        app.style.letter_spacing / 5.0,
                        "Aumenta ou diminui o respiro horizontal entre cada letra.",
                        |this, _, _, cx| {
                            this.style.letter_spacing =
                                (this.style.letter_spacing - 0.2).clamp(0.0, 5.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.letter_spacing =
                                (this.style.letter_spacing + 0.2).clamp(0.0, 5.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        ))
        .child(collapsible_section(
            "sec-typo-pos",
            "Posição Vertical e Ajuste Fino",
            None,
            app.panels.typo_positions,
            "Controles avançados de posição Y (para modo manual) e ajuste fino de largura/altura de 20 em 20 pixels.",
            |this, _, _, cx| {
                this.panels.typo_positions = !this.panels.typo_positions;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(step_control(
                        "top-y",
                        "Posição Y (Topo)",
                        format!("{:.0} px", app.style.top_y),
                        app.style.top_y / app.style.height as f32,
                        "Altura vertical da linha principal (ativo quando Layout Responsivo está desligado).",
                        |this, _, _, cx| {
                            this.style.top_y =
                                (this.style.top_y - 2.0).clamp(12.0, this.style.height as f32 - 20.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.top_y =
                                (this.style.top_y + 2.0).clamp(12.0, this.style.height as f32 - 20.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "div-y",
                        "Posição Y (Linha Central)",
                        format!("{:.0} px", app.style.divider_y),
                        app.style.divider_y / app.style.height as f32,
                        "Altura vertical da linha divisória entre romaji e tradução.",
                        |this, _, _, cx| {
                            this.style.divider_y = (this.style.divider_y - 2.0)
                                .clamp(16.0, this.style.height as f32 - 16.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.divider_y = (this.style.divider_y + 2.0)
                                .clamp(16.0, this.style.height as f32 - 16.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "bot-y",
                        "Posição Y (Tradução)",
                        format!("{:.0} px", app.style.bottom_y),
                        app.style.bottom_y / app.style.height as f32,
                        "Altura vertical da linha de tradução.",
                        |this, _, _, cx| {
                            this.style.bottom_y = (this.style.bottom_y - 2.0)
                                .clamp(24.0, this.style.height as f32 - 10.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.bottom_y = (this.style.bottom_y + 2.0)
                                .clamp(24.0, this.style.height as f32 - 10.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "res-w",
                        "Ajuste Fino Largura",
                        format!("{} px", app.style.width),
                        (app.style.width as f32 - 240.0) / 1680.0,
                        "Aumenta ou diminui a largura do vídeo em passos de 20 pixels.",
                        |this, _, _, cx| {
                            let nw = this.style.width.saturating_sub(20);
                            let nh = this.style.height;
                            this.set_canvas_size(nw, nh);
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            let nw = this.style.width + 20;
                            let nh = this.style.height;
                            this.set_canvas_size(nw, nh);
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "res-h",
                        "Ajuste Fino Altura",
                        format!("{} px", app.style.height),
                        (app.style.height as f32 - 80.0) / 1840.0,
                        "Aumenta ou diminui a altura do vídeo em passos de 20 pixels.",
                        |this, _, _, cx| {
                            let nw = this.style.width;
                            let nh = this.style.height.saturating_sub(20);
                            this.set_canvas_size(nw, nh);
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            let nw = this.style.width;
                            let nh = this.style.height + 20;
                            this.set_canvas_size(nw, nh);
                            cx.notify();
                        },
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        ))
        .into_any_element()
}

pub fn render_motion_sync_tab(app: &StudioApp, cx: &mut Context<StudioApp>) -> AnyElement {
    let ititle = if app.active_field == Some(EditField::IntroTitle) {
        app.edit_buffer.clone()
    } else {
        app.style.intro_title.clone()
    };
    let isub = if app.active_field == Some(EditField::IntroSubtitle) {
        app.edit_buffer.clone()
    } else {
        app.style.intro_subtitle.clone()
    };
    let manual_count = app.lines.iter().filter(|l| l.manual_sync).count();
    let eff_badge = app.effective_sync_badge();
    let cur_line = app.lines.get(app.selected_line);
    let cur_span_label = cur_line
        .map(|l| format!("{:.2}s → {:.2}s", l.sing_start, l.sing_end))
        .unwrap_or_else(|| "—".to_string());

    // Build 16-bar velocity profile from the selected line's actual progress_lut
    let mut curve_bars: Vec<f32> = Vec::with_capacity(16);
    if let Some(line) = cur_line {
        let mut raw_v = Vec::with_capacity(16);
        for b in 0..16 {
            let u0 = b as f64 / 16.0;
            let u1 = (b + 1) as f64 / 16.0;
            let dp = (line.progress_at_normalized(u1) - line.progress_at_normalized(u0)).max(0.0);
            raw_v.push(dp);
        }
        let max_v = raw_v.iter().copied().fold(0.001_f32, f32::max);
        for v in raw_v {
            // Normalize: linear has uniform ~12px bars; vocal/syllable visibly pulse 3px..22px!
            let rel = if (max_v - 1.0 / 16.0).abs() < 0.004 {
                0.52
            } else {
                (v / max_v).clamp(0.12, 1.0)
            };
            curve_bars.push(3.0 + rel * 19.0);
        }
    } else {
        curve_bars.resize(16, 10.0);
    }

    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(collapsible_section(
            "sec-sync-core",
            "Sincronismo e Offset Global",
            Some(format!("{:+} ms", app.style.global_offset_ms)),
            app.panels.sync_core,
            "Controla como a letra acompanha a música e permite atrasar/adiantar todas as linhas de uma vez.",
            |this, _, _, cx| {
                this.panels.sync_core = !this.panels.sync_core;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .children(SyncMode::ALL.iter().map(|&sm| {
                                let shint = match sm {
                                    SyncMode::Auto => "Automático: usa tags <mm:ss.xx> se houver, senão guia pela voz do áudio, ou linear.",
                                    SyncMode::VocalGuided => "Guiado por Voz: acompanha a energia vocal real do áudio (acelera nas sílabas cantadas e segura nas respirações).",
                                    SyncMode::Linear => "Linear: preenche cada linha em velocidade perfeitamente constante do início ao fim.",
                                    SyncMode::EnhancedLrc => "Sílabas / Enhanced: usa tags <mm:ss.xx> se existirem, ou gera ritmo silábico automático com micro-pausas nas palavras e vírgulas.",
                                    SyncMode::ManualTap => "Manual-Tap: crava cada sílaba manualmente apertando a barra de espaço no ritmo da música (salva como Enhanced LRC!).",
                                };
                                pill_button(
                                    ("sync-mode", sm as usize),
                                    sm.label(),
                                    app.style.sync_mode == sm,
                                    shint,
                                    move |this, _, _, cx| {
                                        this.set_sync_mode(sm);
                                        if sm == SyncMode::ManualTap {
                                            this.open_tap_popup();
                                        }
                                        cx.notify();
                                    },
                                    cx,
                                )
                            })),
                    )
                    // Live 16-bar Sync Curve Mini-Visualizer
                    .child(with_hover_hint(
                        div()
                            .id("sync-curve-viz")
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
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_xs()
                                    .child(
                                        div()
                                            .text_color(rgb(ACCENT))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .child(format!("Ativo: {}", eff_badge)),
                                    )
                                    .child(
                                        div()
                                            .text_color(rgb(TEXT_MUTED))
                                            .child(cur_span_label),
                                    ),
                            )
                            .child(
                                div()
                                    .h(px(24.0))
                                    .w_full()
                                    .flex()
                                    .items_end()
                                    .gap_0p5()
                                    .children(curve_bars.into_iter().map(|bh| {
                                        div()
                                            .flex_1()
                                            .h(px(bh))
                                            .rounded_sm()
                                            .bg(rgb(ACCENT))
                                    })),
                            ),
                        "Visualizador ao vivo da velocidade da varredura na linha atual: barras uniformes = Linear; picos e vales = ritmo Vocal ou por Sílabas.",
                        cx,
                    ))
                    .child(pill_button(
                        "btn-open-tap-popup",
                        "🎹 Cravar Sílabas (Popup Espaço)",
                        app.style.sync_mode == SyncMode::ManualTap,
                        "Abre o popup de Manual-Tap onde você aperta a barra de espaço no ritmo de cada sílaba cantada.",
                        |this, _, _, cx| {
                            this.open_tap_popup();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "vocal-w",
                        "Peso da Curva Vocal",
                        format!("{:.0}%", app.style.vocal_weight * 100.0),
                        app.style.vocal_weight,
                        "Define o quanto a varredura segue a voz real do áudio (0% = linear constante, 100% = totalmente guiado pela voz).",
                        |this, _, _, cx| {
                            let next = this.style.vocal_weight - 0.1;
                            this.set_vocal_weight(next);
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            let next = this.style.vocal_weight + 0.1;
                            this.set_vocal_weight(next);
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(step_control(
                        "offset-ms",
                        "Offset Global de Tempo",
                        format!("{:+} ms", app.style.global_offset_ms),
                        (app.style.global_offset_ms as f32 + 2000.0) / 4000.0,
                        "Desloca TODA a letra mais cedo (negativo) ou mais tarde (positivo) em passos de 50 ms — aplicado imediatamente e salvo no LRC.",
                        |this, _, _, cx| {
                            let next = this.style.global_offset_ms - 50;
                            this.set_global_offset_ms(next);
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            let next = this.style.global_offset_ms + 50;
                            this.set_global_offset_ms(next);
                            cx.notify();
                        },
                        cx,
                    ))
                    .when(manual_count > 0, |d| {
                        d.child(pill_button(
                            "btn-reset-manual-sync",
                            format!("🔓 Resetar Sync Manual ({})", manual_count),
                            false,
                            "Remove a proteção manual de todas as linhas editadas e recalcula o sincronismo automaticamente.",
                            |this, _, _, cx| {
                                this.reset_all_manual_sync();
                                cx.notify();
                            },
                            cx,
                        ))
                    })
                    .into_any_element()
            },
            cx,
        ))
        .child(collapsible_section(
            "sec-sync-extras",
            "Animação e Cartão de Abertura",
            None,
            app.panels.sync_extras,
            "Configura suavização da barra de karaokê, linha divisória, pontos de contagem regressiva (• • •) e cartão inicial.",
            |this, _, _, cx| {
                this.panels.sync_extras = !this.panels.sync_extras;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(step_control(
                        "feather",
                        "Suavização da Varredura",
                        format!("{:.0} px", app.style.sweep_feather),
                        app.style.sweep_feather / 40.0,
                        "Controla o degradê suave na fronteira entre a parte já cantada e a ainda não cantada.",
                        |this, _, _, cx| {
                            this.style.sweep_feather =
                                (this.style.sweep_feather - 2.0).clamp(2.0, 40.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.sweep_feather =
                                (this.style.sweep_feather + 2.0).clamp(2.0, 40.0);
                            this.mark_dirty();
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .py_0p5()
                            .child(div().text_xs().text_color(rgb(TEXT_MUTED)).child("Divisória"))
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .children(HairlineStyle::ALL.iter().map(|&hs| {
                                        pill_button(
                                            ("hline", hs as usize),
                                            hs.label(),
                                            app.style.hairline_style == hs,
                                            "Estilo da linha horizontal entre romaji e tradução (Glint com brilho, Minimal discreta ou Nenhuma).",
                                            move |this, _, _, cx| {
                                                this.style.hairline_style = hs;
                                                this.mark_dirty();
                                                cx.notify();
                                            },
                                            cx,
                                        )
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .child(pill_button(
                                "tog-dots",
                                if app.style.show_lead_in_dots {
                                    "✓ Pontos (• • •)"
                                } else {
                                    "✗ Pontos (• • •)"
                                },
                                app.style.show_lead_in_dots,
                                "Exibe 3 pontinhos pulsantes antes da voz entrar após pausas instrumentais longas.",
                                |this, _, _, cx| {
                                    this.style.show_lead_in_dots = !this.style.show_lead_in_dots;
                                    this.mark_dirty();
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(pill_button(
                                "tog-intro",
                                if app.style.show_intro_card {
                                    "✓ Cartão Intro"
                                } else {
                                    "✗ Cartão Intro"
                                },
                                app.style.show_intro_card,
                                "Exibe um cartão elegante com título e artista no começo da música antes da primeira linha.",
                                |this, _, _, cx| {
                                    this.style.show_intro_card = !this.style.show_intro_card;
                                    this.mark_dirty();
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    .child(editable_box(
                        "edit-intro-t",
                        "Título do Cartão de Abertura",
                        ititle,
                        app.active_field == Some(EditField::IntroTitle),
                        "Texto principal exibido no cartão de abertura do vídeo.",
                        |this, _, _, cx| {
                            this.begin_edit(EditField::IntroTitle);
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(editable_box(
                        "edit-intro-s",
                        "Subtítulo do Cartão de Abertura",
                        isub,
                        app.active_field == Some(EditField::IntroSubtitle),
                        "Texto secundário (artista/álbum) exibido no cartão de abertura.",
                        |this, _, _, cx| {
                            this.begin_edit(EditField::IntroSubtitle);
                            cx.notify();
                        },
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        ))
        .into_any_element()
}

pub fn render_export_tab(app: &StudioApp, cx: &mut Context<StudioApp>) -> AnyElement {
    let exporting = app.export_job.is_some();
    let prog_frac = app
        .export_job
        .as_ref()
        .map(|j| j.progress.fraction())
        .unwrap_or(0.0);

    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(collapsible_section(
            "sec-exp-settings",
            "Formato e Qualidade",
            Some(format!("{} fps", app.style.fps)),
            app.panels.export_settings,
            "Configura codec transparente (WebM VP9 ou MOV ProRes 4444), FPS, qualidade CRF e inclusão de áudio.",
            |this, _, _, cx| {
                this.panels.export_settings = !this.panels.export_settings;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .children(ExportFormat::ALL.iter().map(|&fmt| {
                                let fhint = match fmt {
                                    ExportFormat::WebmVp9 => "WebM VP9 Alpha: arquivo leve com transparência real, ideal para OBS, Discord e navegadores.",
                                    ExportFormat::MovProRes4444 => "MOV ProRes 4444: qualidade de edição profissional com canal alfa para Premiere, DaVinci e After Effects.",
                                };
                                pill_button(
                                    ("exp-fmt", fmt as usize),
                                    fmt.label(),
                                    app.style.export_format == fmt,
                                    fhint,
                                    move |this, _, _, cx| {
                                        this.style.export_format = fmt;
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
                            .child(div().text_xs().text_color(rgb(TEXT_MUTED)).child("FPS"))
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(pill_button(
                                        "fps-30",
                                        "30 fps",
                                        app.style.fps == 30,
                                        "Exporta a 30 quadros/s: mais rápido de renderizar e arquivo menor.",
                                        |this, _, _, cx| {
                                            this.style.fps = 30;
                                            cx.notify();
                                        },
                                        cx,
                                    ))
                                    .child(pill_button(
                                        "fps-60",
                                        "60 fps",
                                        app.style.fps == 60,
                                        "Exporta a 60 quadros/s: varredura karaokê ultra fluida.",
                                        |this, _, _, cx| {
                                            this.style.fps = 60;
                                            cx.notify();
                                        },
                                        cx,
                                    )),
                            ),
                    )
                    .child(step_control(
                        "exp-crf",
                        "Qualidade CRF (menor = melhor)",
                        format!("CRF {}", app.style.crf),
                        1.0 - ((app.style.crf as f32 - 10.0) / 25.0),
                        "Qualidade de compressão do vídeo (18–24 é o ponto ideal; menor = maior qualidade e arquivo maior).",
                        |this, _, _, cx| {
                            this.style.crf = (this.style.crf + 2).min(35);
                            cx.notify();
                        },
                        |this, _, _, cx| {
                            this.style.crf = this.style.crf.saturating_sub(2).max(10);
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(pill_button(
                        "tog-audio",
                        if app.style.include_audio {
                            "✓ Incluir faixa de áudio"
                        } else {
                            "✗ Apenas overlay silencioso"
                        },
                        app.style.include_audio,
                        "Define se a música carregada será embutida no vídeo final ou se exportará apenas a legenda transparente.",
                        |this, _, _, cx| {
                            this.style.include_audio = !this.style.include_audio;
                            cx.notify();
                        },
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        ))
        .child(collapsible_section(
            "sec-exp-presets",
            "Presets de Estilo (JSON)",
            None,
            app.panels.export_presets,
            "Salve ou recarregue todas as suas configurações de cores, fonte e tamanho em um arquivo JSON reutilizável.",
            |this, _, _, cx| {
                this.panels.export_presets = !this.panels.export_presets;
                cx.notify();
            },
            |cx| {
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .child(pill_button(
                        "btn-save-preset",
                        "Salvar Preset JSON",
                        false,
                        "Exporta suas cores, fonte, resolução e estilo atuais para um arquivo .json reutilizável.",
                        |this, _, _, cx| {
                            this.save_preset_dialog(cx);
                        },
                        cx,
                    ))
                    .child(pill_button(
                        "btn-load-preset",
                        "Carregar Preset JSON",
                        false,
                        "Carrega um arquivo .json de estilo salvo anteriormente.",
                        |this, _, _, cx| {
                            this.load_preset_dialog(cx);
                        },
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        ))
        .when(exporting, |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(BG_CARD))
                    .border_1()
                    .border_color(rgb(ACCENT))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_xs()
                            .text_color(rgb(TEXT_PRIMARY))
                            .child("Renderizando...")
                            .child(format!("{:.1}%", prog_frac * 100.0)),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded_full()
                            .bg(rgb(TRACK_BG))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(prog_frac))
                                    .bg(rgb(ACCENT))
                                    .rounded_full(),
                            ),
                    )
                    .child(with_hover_hint(
                        div()
                            .id("btn-cancel-exp")
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(rgb(DANGER_BG))
                            .border_1()
                            .border_color(rgb(DANGER))
                            .text_xs()
                            .text_color(rgb(0xE8B2BA))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ref job) = this.export_job {
                                    job.progress
                                        .cancelled
                                        .store(true, std::sync::atomic::Ordering::Relaxed);
                                }
                                cx.notify();
                            }))
                            .child("Cancelar Exportação"),
                        "Interrompe a renderização do vídeo imediatamente.",
                        cx,
                    )),
            )
        })
        .when(!exporting, |d| {
            let ext = app.style.export_format.extension();
            d.child(with_hover_hint(
                div()
                    .id("btn-export-video")
                    .w_full()
                    .py_2()
                    .rounded_md()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(rgb(if app.ffmpeg_ok { ACCENT } else { 0x303746 }))
                    .text_sm()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(if app.ffmpeg_ok { 0x0B0F17 } else { TEXT_MUTED }))
                    .hover(|s| s.bg(rgb(if app.ffmpeg_ok { 0x82AFD6 } else { 0x353D4D })))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_video_dialog(cx);
                    }))
                    .child(format!("Exportar Vídeo (.{})", ext)),
                "Escolhe onde salvar e renderiza o vídeo karaokê final com fundo 100% transparente usando todos os seus ajustes.",
                cx,
            ))
        })
        .into_any_element()
}
