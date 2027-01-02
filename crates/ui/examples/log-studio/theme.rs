//! Obsidian-Violet & Coral forensic theme tokens and reusable `rsx!` primitives for `log-studio`.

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

pub fn install_studio_theme(mode: ThemeMode) {
    let light = ThemeTokens {
        surface_canvas: Color::rgb(248, 247, 252),
        surface_panel: Color::rgb(255, 255, 255),
        surface_control: Color::rgb(240, 238, 248),
        surface_popup: Color::rgb(255, 255, 255),
        text_primary: Color::rgb(24, 20, 38),
        text_muted: Color::rgb(104, 98, 128),
        text_title: Color::rgb(16, 12, 30),
        text_on_accent: Color::rgb(255, 255, 255),
        border_normal: Color::rgb(222, 217, 238),
        border_focus: Color::rgb(124, 58, 237),
        accent_primary: Color::rgb(124, 58, 237),
        accent_hover: Color::rgb(109, 40, 217),
        accent_active: Color::rgb(91, 33, 182),
        status_success: Color::rgb(22, 163, 74),
        status_warning: Color::rgb(217, 119, 6),
        status_danger: Color::rgb(225, 29, 72),
        disabled_bg: Color::rgb(229, 226, 238),
    };
    let dark = ThemeTokens {
        surface_canvas: Color::rgb(15, 13, 24),
        surface_panel: Color::rgb(23, 20, 36),
        surface_control: Color::rgb(35, 31, 54),
        surface_popup: Color::rgb(27, 24, 42),
        text_primary: Color::rgb(240, 238, 250),
        text_muted: Color::rgb(156, 150, 184),
        text_title: Color::rgb(255, 255, 255),
        text_on_accent: Color::rgb(255, 255, 255),
        border_normal: Color::rgb(54, 48, 82),
        border_focus: Color::rgb(167, 139, 250),
        accent_primary: Color::rgb(139, 92, 246),
        accent_hover: Color::rgb(167, 139, 250),
        accent_active: Color::rgb(124, 58, 237),
        status_success: Color::rgb(52, 211, 153),
        status_warning: Color::rgb(251, 191, 36),
        status_danger: Color::rgb(251, 113, 133),
        disabled_bg: Color::rgb(46, 42, 66),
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
                max_h={560}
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
