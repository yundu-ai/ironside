//! Custom dual light/dark palette and reusable `rsx!` UI kit primitives for `workspace-pilot`.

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

pub fn install_pilot_theme(mode: ThemeMode) {
    let light = ThemeTokens {
        surface_canvas: Color::rgb(246, 248, 252),
        surface_panel: Color::rgb(255, 255, 255),
        surface_control: Color::rgb(238, 242, 248),
        surface_popup: Color::rgb(255, 255, 255),
        text_primary: Color::rgb(17, 24, 39),
        text_muted: Color::rgb(96, 109, 128),
        text_title: Color::rgb(11, 18, 32),
        text_on_accent: Color::rgb(255, 255, 255),
        border_normal: Color::rgb(216, 224, 236),
        border_focus: Color::rgb(37, 99, 235),
        accent_primary: Color::rgb(37, 99, 235),
        accent_hover: Color::rgb(29, 78, 216),
        accent_active: Color::rgb(30, 64, 175),
        status_success: Color::rgb(22, 163, 74),
        status_warning: Color::rgb(217, 119, 6),
        status_danger: Color::rgb(220, 38, 38),
        disabled_bg: Color::rgb(226, 232, 240),
    };
    let dark = ThemeTokens {
        surface_canvas: Color::rgb(13, 18, 28),
        surface_panel: Color::rgb(20, 27, 41),
        surface_control: Color::rgb(30, 41, 59),
        surface_popup: Color::rgb(24, 32, 48),
        text_primary: Color::rgb(238, 242, 249),
        text_muted: Color::rgb(148, 163, 184),
        text_title: Color::rgb(255, 255, 255),
        text_on_accent: Color::rgb(12, 18, 28),
        border_normal: Color::rgb(46, 59, 82),
        border_focus: Color::rgb(245, 158, 11),
        accent_primary: Color::rgb(245, 158, 11),
        accent_hover: Color::rgb(217, 119, 6),
        accent_active: Color::rgb(180, 83, 9),
        status_success: Color::rgb(52, 211, 153),
        status_warning: Color::rgb(251, 191, 36),
        status_danger: Color::rgb(248, 113, 113),
        disabled_bg: Color::rgb(45, 55, 72),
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
            p={12}
            bg={t.surface_panel}
            rounded={8}
            border={(1, t.border_normal)}
        >
            {children}
        </Col>
    }
}

pub fn kpi_card(title_text: &str, value: String, subtitle: String, accent: Color) -> WidgetNode {
    let t = current_theme_tokens();
    rsx! {
        <Col
            gap={3}
            px={12}
            py={10}
            bg={t.surface_panel}
            rounded={8}
            border={(1, t.border_normal)}
            grow={1}
        >
            {muted(title_text)}
            <Text color={accent} font-size={18}>{value}</Text>
            <Text color={t.text_muted} font-size={11}>{subtitle}</Text>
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
                max_h={580}
                overflow={Overflow::Auto}
                p={18}
                bg={t.surface_popup}
                rounded={10}
                border={(1, t.border_normal)}
            >
                {title(title_text, 16.0)}
                {divider()}
                {body_nodes}
            </Col>
        </Overlay>
    }
}
