use crate::ui::state::StudioApp;
use gpui::{div, prelude::*, px, rgb, AnyElement, ClickEvent, Context, Div, Stateful};

// Calm, low-saturation Slate Graphite studio palette
pub const BG_ROOT: u32 = 0x0F1116;
pub const BG_PANEL: u32 = 0x151820;
pub const BG_CARD: u32 = 0x1C202B;
pub const BG_INPUT: u32 = 0x11141B;
pub const BORDER_SUBTLE: u32 = 0x282E3C;
pub const BORDER_FOCUS: u32 = 0x7BA4CC;
pub const TEXT_PRIMARY: u32 = 0xE1E6EF;
pub const TEXT_MUTED: u32 = 0x8E97A8;
pub const ACCENT: u32 = 0x6E9EC9;
pub const ACCENT_SOFT: u32 = 0x223042;
pub const ACCENT_HOVER: u32 = 0x2A3B52;
pub const CARD_HOVER: u32 = 0x242A38;
pub const TRACK_BG: u32 = 0x232836;
pub const DANGER: u32 = 0xB85C69;
pub const DANGER_BG: u32 = 0x2B1B20;
pub const SUCCESS: u32 = 0x5FA884;
pub const HINT_YELLOW_RGB: u32 = 0xF3D36B;

pub fn with_hover_hint(
    el: Stateful<Div>,
    hint: &'static str,
    cx: &mut Context<StudioApp>,
) -> Stateful<Div> {
    el.on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
        if *hovered {
            this.set_hover_hint(hint);
        } else {
            this.clear_hover_hint(hint);
        }
        cx.notify();
    }))
}

pub fn rail_icon_button(
    id: impl Into<gpui::ElementId>,
    icon: &'static str,
    badge: Option<String>,
    active: bool,
    dot_color: Option<u32>,
    indicator_on_left: bool,
    hint: &'static str,
    on_click: impl Fn(&mut StudioApp, &ClickEvent, &mut gpui::Window, &mut Context<StudioApp>) + 'static,
    cx: &mut Context<StudioApp>,
) -> Stateful<Div> {
    let mut btn = div()
        .id(id)
        .relative()
        .w(px(36.0))
        .h(px(36.0))
        .rounded_md()
        .cursor_pointer()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(rgb(if active { ACCENT } else { 0x232836 }))
        .bg(rgb(if active { ACCENT_SOFT } else { 0x171B24 }))
        .text_color(rgb(if active { 0xF4F7FC } else { TEXT_PRIMARY }))
        .hover(|s| s.bg(rgb(if active { ACCENT_HOVER } else { CARD_HOVER })))
        .on_click(cx.listener(on_click))
        .child(div().text_sm().child(icon));

    if active {
        let mut bar = div()
            .absolute()
            .top(px(9.0))
            .w(px(3.0))
            .h(px(18.0))
            .rounded_full()
            .bg(rgb(ACCENT));
        bar = if indicator_on_left {
            bar.left(px(-6.0))
        } else {
            bar.right(px(-6.0))
        };
        btn = btn.child(bar);
    }

    if let Some(col) = dot_color {
        btn = btn.child(
            div()
                .absolute()
                .top(px(4.0))
                .right(px(4.0))
                .w(px(6.0))
                .h(px(6.0))
                .rounded_full()
                .bg(rgb(col)),
        );
    }

    if let Some(b) = badge {
        btn = btn.child(
            div()
                .text_size(px(9.0))
                .text_color(rgb(TEXT_MUTED))
                .child(b),
        );
    }

    with_hover_hint(btn, hint, cx)
}

pub fn pill_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    active: bool,
    hint: &'static str,
    on_click: impl Fn(&mut StudioApp, &ClickEvent, &mut gpui::Window, &mut Context<StudioApp>) + 'static,
    cx: &mut Context<StudioApp>,
) -> Stateful<Div> {
    with_hover_hint(
        div()
            .id(id)
            .px_2()
            .py_1()
            .rounded_md()
            .text_xs()
            .cursor_pointer()
            .border_1()
            .border_color(rgb(if active { ACCENT } else { BORDER_SUBTLE }))
            .bg(rgb(if active { ACCENT_SOFT } else { BG_CARD }))
            .text_color(rgb(if active { 0xF4F7FC } else { TEXT_PRIMARY }))
            .hover(|s| s.bg(rgb(if active { ACCENT_HOVER } else { CARD_HOVER })))
            .on_click(cx.listener(on_click))
            .child(label.into()),
        hint,
        cx,
    )
}

pub fn step_control(
    id_prefix: &'static str,
    label: &str,
    value_text: String,
    fill_frac: f32,
    hint: &'static str,
    on_dec: impl Fn(&mut StudioApp, &ClickEvent, &mut gpui::Window, &mut Context<StudioApp>) + 'static,
    on_inc: impl Fn(&mut StudioApp, &ClickEvent, &mut gpui::Window, &mut Context<StudioApp>) + 'static,
    cx: &mut Context<StudioApp>,
) -> AnyElement {
    let frac = fill_frac.clamp(0.0, 1.0);
    with_hover_hint(
        div()
            .id((id_prefix, 0usize))
            .flex()
            .flex_col()
            .gap_1()
            .py_1()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .text_xs()
                    .child(div().text_color(rgb(TEXT_MUTED)).child(label.to_string()))
                    .child(div().text_color(rgb(TEXT_PRIMARY)).child(value_text)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .id((id_prefix, 1usize))
                            .w(px(22.0))
                            .h(px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_sm()
                            .bg(rgb(BG_CARD))
                            .border_1()
                            .border_color(rgb(BORDER_SUBTLE))
                            .text_xs()
                            .text_color(rgb(TEXT_PRIMARY))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(CARD_HOVER)))
                            .on_click(cx.listener(on_dec))
                            .child("−"),
                    )
                    .child(
                        div()
                            .flex_1()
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
                    .child(
                        div()
                            .id((id_prefix, 2usize))
                            .w(px(22.0))
                            .h(px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_sm()
                            .bg(rgb(BG_CARD))
                            .border_1()
                            .border_color(rgb(BORDER_SUBTLE))
                            .text_xs()
                            .text_color(rgb(TEXT_PRIMARY))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(CARD_HOVER)))
                            .on_click(cx.listener(on_inc))
                            .child("+"),
                    ),
            ),
        hint,
        cx,
    )
    .into_any_element()
}

pub fn editable_box(
    id: impl Into<gpui::ElementId>,
    label: &str,
    display_val: String,
    is_editing: bool,
    hint: &'static str,
    on_click: impl Fn(&mut StudioApp, &ClickEvent, &mut gpui::Window, &mut Context<StudioApp>) + 'static,
    cx: &mut Context<StudioApp>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .child(div().text_xs().text_color(rgb(TEXT_MUTED)).child(label.to_string()))
        .child(with_hover_hint(
            div()
                .id(id)
                .px_2()
                .py_1()
                .min_h(px(26.0))
                .rounded_sm()
                .bg(rgb(BG_INPUT))
                .border_1()
                .border_color(rgb(if is_editing { BORDER_FOCUS } else { BORDER_SUBTLE }))
                .text_xs()
                .text_color(rgb(TEXT_PRIMARY))
                .cursor_pointer()
                .hover(|s| s.border_color(rgb(if is_editing { BORDER_FOCUS } else { 0x3D475C })))
                .on_click(cx.listener(on_click))
                .child(if is_editing {
                    format!("{}▎", display_val)
                } else if display_val.is_empty() {
                    "—".to_string()
                } else {
                    display_val
                }),
            hint,
            cx,
        ))
        .into_any_element()
}

pub fn collapsible_section(
    id: impl Into<gpui::ElementId>,
    title: &str,
    badge: Option<String>,
    open: bool,
    hint: &'static str,
    on_toggle: impl Fn(&mut StudioApp, &ClickEvent, &mut gpui::Window, &mut Context<StudioApp>) + 'static,
    body: impl FnOnce(&mut Context<StudioApp>) -> AnyElement,
    cx: &mut Context<StudioApp>,
) -> AnyElement {
    let chevron = if open { "▾" } else { "▸" };
    let header = with_hover_hint(
        div()
            .id(id)
            .px_2()
            .py_1p5()
            .rounded_md()
            .bg(rgb(BG_CARD))
            .border_1()
            .border_color(rgb(BORDER_SUBTLE))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_between()
            .hover(|s| s.bg(rgb(CARD_HOVER)))
            .on_click(cx.listener(on_toggle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(div().text_xs().text_color(rgb(ACCENT)).child(chevron))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT_PRIMARY))
                            .child(title.to_string()),
                    ),
            )
            .when_some(badge, |d, b| {
                d.child(div().text_xs().text_color(rgb(TEXT_MUTED)).child(b))
            }),
        hint,
        cx,
    );

    let body_el = if open { Some(body(cx)) } else { None };

    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(header)
        .when_some(body_el, |d, content| {
            d.child(
                div()
                    .px_2()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(0x13161D))
                    .border_1()
                    .border_color(rgb(0x222733))
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(content),
            )
        })
        .into_any_element()
}
