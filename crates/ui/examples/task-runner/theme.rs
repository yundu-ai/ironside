//! Industrial Graphite & Emerald theme tokens and `rsx!` primitives for `task-runner`.

use ironside_core::component::{OverlaySpec, WidgetNode};
use ironside_core::semantic::SemanticKey;
use ironside_core::style::{Border, BorderStyle, Color, Overflow, Style};
use ironside_widget::{
    ThemeMode, ThemePalette, ThemeTokens, current_theme_tokens, rsx, set_custom_theme_palette,
    set_theme_mode,
};

pub fn key(raw: &str) -> SemanticKey {
    SemanticKey::new(raw).expect("valid static semantic key")
}

pub fn install_runner_theme(mode: ThemeMode) {
    let light = ThemeTokens {
        surface_canvas: Color::rgb(244, 247, 246),
        surface_panel: Color::rgb(255, 255, 255),
        surface_control: Color::rgb(235, 241, 239),
        surface_popup: Color::rgb(255, 255, 255),
        text_primary: Color::rgb(17, 24, 28),
        text_muted: Color::rgb(92, 107, 102),
        text_title: Color::rgb(9, 18, 16),
        text_on_accent: Color::rgb(255, 255, 255),
        border_normal: Color::rgb(212, 224, 220),
        border_focus: Color::rgb(5, 150, 105),
        accent_primary: Color::rgb(5, 150, 105),
        accent_hover: Color::rgb(4, 120, 87),
        accent_active: Color::rgb(6, 95, 70),
        status_success: Color::rgb(22, 163, 74),
        status_warning: Color::rgb(217, 119, 6),
        status_danger: Color::rgb(220, 38, 38),
        disabled_bg: Color::rgb(222, 229, 226),
    };
    let dark = ThemeTokens {
        surface_canvas: Color::rgb(14, 17, 21),
        surface_panel: Color::rgb(21, 26, 33),
        surface_control: Color::rgb(31, 39, 49),
        surface_popup: Color::rgb(24, 30, 38),
        text_primary: Color::rgb(236, 243, 240),
        text_muted: Color::rgb(142, 158, 165),
        text_title: Color::rgb(255, 255, 255),
        text_on_accent: Color::rgb(8, 22, 18),
        border_normal: Color::rgb(48, 58, 70),
        border_focus: Color::rgb(16, 185, 129),
        accent_primary: Color::rgb(16, 185, 129),
        accent_hover: Color::rgb(52, 211, 153),
        accent_active: Color::rgb(5, 150, 105),
        status_success: Color::rgb(52, 211, 153),
        status_warning: Color::rgb(251, 191, 36),
        status_danger: Color::rgb(248, 113, 113),
        disabled_bg: Color::rgb(44, 52, 62),
    };
    set_custom_theme_palette(ThemePalette::new(light, dark));
    set_theme_mode(mode);
}

pub fn card(children: Vec<WidgetNode>, gap: f32) -> WidgetNode {
    let t = current_theme_tokens();
    rsx! {
        <Col
            items-stretch
            gap={gap}
            p={11}
            bg={t.surface_panel}
            rounded={8}
            border={(1, t.border_normal)}
        >
            {children}
        </Col>
    }
}

pub fn title(text: impl Into<String>, size: f32) -> WidgetNode {
    let t = current_theme_tokens();
    let content = text.into();
    rsx! { <Text color={t.text_title} font-size={size}>{content}</Text> }
}

pub fn body(text: impl Into<String>) -> WidgetNode {
    let t = current_theme_tokens();
    let content = text.into();
    rsx! { <Text color={t.text_primary} font-size={13}>{content}</Text> }
}

pub fn muted(text: impl Into<String>) -> WidgetNode {
    let t = current_theme_tokens();
    let content = text.into();
    rsx! { <Text color={t.text_muted} font-size={12}>{content}</Text> }
}

pub fn badge(text: impl Into<String>, fg: Color) -> WidgetNode {
    let t = current_theme_tokens();
    let content = text.into();
    rsx! {
        <Container
            px={8}
            py={2}
            bg={t.surface_control}
            rounded={999}
            border={(1, t.border_normal)}
        >
            <Text color={fg} font-size={11}>{content}</Text>
        </Container>
    }
}

pub fn divider() -> WidgetNode {
    let t = current_theme_tokens();
    rsx! { <Block h={1} bg={t.border_normal} /> }
}

pub fn subtle_button(
    label: impl Into<String>,
    sem: &str,
    on_click: impl Fn() + 'static,
) -> WidgetNode {
    let t = current_theme_tokens();
    let style = Style {
        background_color: Some(t.surface_control),
        color: Some(t.text_primary),
        border: Some(Border {
            width: 1.0,
            color: t.border_normal,
            style: BorderStyle::Solid,
        }),
        ..Style::empty()
    };
    rsx! {
        <Button label={label} semantic_key={key(sem)} style={style} on_click={on_click} />
    }
}

pub fn nav_button(
    label: impl Into<String>,
    sem: &str,
    active: bool,
    on_click: impl Fn() + 'static,
) -> WidgetNode {
    let t = current_theme_tokens();
    let style = if active {
        Style {
            background_color: Some(t.accent_primary),
            color: Some(t.text_on_accent),
            ..Style::empty()
        }
    } else {
        Style {
            background_color: Some(t.surface_control),
            color: Some(t.text_primary),
            border: Some(Border {
                width: 1.0,
                color: t.border_normal,
                style: BorderStyle::Solid,
            }),
            ..Style::empty()
        }
    };
    rsx! {
        <Button label={label} semantic_key={key(sem)} style={style} on_click={on_click} />
    }
}

pub fn danger_button(
    label: impl Into<String>,
    sem: &str,
    on_click: impl Fn() + 'static,
) -> WidgetNode {
    let t = current_theme_tokens();
    let style = Style {
        background_color: Some(t.status_danger),
        color: Some(Color::white()),
        ..Style::empty()
    };
    rsx! {
        <Button label={label} semantic_key={key(sem)} style={style} on_click={on_click} />
    }
}

pub fn modal(title_text: impl Into<String>, width: f32, body_nodes: Vec<WidgetNode>) -> WidgetNode {
    let t = current_theme_tokens();
    rsx! {
        <Overlay spec={OverlaySpec::modal()}>
            <Col
                gap={10}
                w={width}
                max_h={540}
                overflow={Overflow::Auto}
                p={18}
                bg={t.surface_popup}
                rounded={10}
                border={(1, t.border_normal)}
            >
                {title(title_text, 15.5)}
                {divider()}
                {body_nodes}
            </Col>
        </Overlay>
    }
}
