use syn::parse::ParseStream;
use syn::{Expr, Ident, Result, Token, parenthesized};

use crate::parse::UiAttr;

pub(crate) enum StyleShorthand {
    Pad(Expr),
    PadX(Expr),
    PadY(Expr),
    PadStart(Expr),
    PadEnd(Expr),
    Gap(Expr),
    Bg(Expr),
    Color(Expr),
    FontSize(Expr),
    Bold(Expr),
    Rounded(Expr),
    Width(Expr),
    Height(Expr),
    ItemsCenter(Expr),
    CursorPointer(Expr),
}

pub(crate) fn try_parse_shorthand(
    name: &str,
    input: ParseStream<'_>,
) -> Result<Option<StyleShorthand>> {
    let ctor: fn(Expr) -> StyleShorthand = match name {
        "p" => StyleShorthand::Pad,
        "px" => StyleShorthand::PadX,
        "py" => StyleShorthand::PadY,
        "p_start" => StyleShorthand::PadStart,
        "p_end" => StyleShorthand::PadEnd,
        "gap" => StyleShorthand::Gap,
        "bg" => StyleShorthand::Bg,
        "color" => StyleShorthand::Color,
        "font_size" => StyleShorthand::FontSize,
        "bold" => StyleShorthand::Bold,
        "rounded" => StyleShorthand::Rounded,
        "w" => StyleShorthand::Width,
        "h" => StyleShorthand::Height,
        "items_center" => StyleShorthand::ItemsCenter,
        "cursor_pointer" => StyleShorthand::CursorPointer,
        _ => return Ok(None),
    };
    let _: Token![:] = input.parse()?;
    Ok(Some(ctor(input.parse()?)))
}

pub(crate) fn parse_attr(input: ParseStream<'_>) -> Result<UiAttr> {
    let ident: Ident = input.parse()?;
    let name = ident.to_string();
    match name.as_str() {
        "style" => {
            let _: Token![:] = input.parse()?;
            let expr: Expr = input.parse()?;
            Ok(UiAttr::Style(expr))
        }
        "semantics" => {
            let _: Token![:] = input.parse()?;
            let expr: Expr = input.parse()?;
            Ok(UiAttr::Semantics(expr))
        }
        "on_event" => {
            let ctx = if input.peek(syn::token::Paren) {
                let content;
                parenthesized!(content in input);
                Some(content.parse::<Ident>()?)
            } else {
                None
            };
            let _: Token![:] = input.parse()?;
            let handler: Expr = input.parse()?;
            Ok(UiAttr::OnEvent { ctx, handler })
        }
        "on_click" => {
            let _: Token![:] = input.parse()?;
            let handler: Expr = input.parse()?;
            Ok(UiAttr::OnClick { handler })
        }
        "focusable" => {
            let ctx = if input.peek(syn::token::Paren) {
                let content;
                parenthesized!(content in input);
                Some(content.parse::<Ident>()?)
            } else {
                None
            };
            let _: Token![:] = input.parse()?;
            let value: Expr = input.parse()?;
            Ok(UiAttr::Focusable { ctx, value })
        }
        other => {
            if let Some(sh) = try_parse_shorthand(other, input)? {
                return Ok(UiAttr::StyleShorthand(sh));
            }
            Err(syn::Error::new(
                ident.span(),
                format!(
                    "unknown `ui!` attribute `{other}`; expected `style`, shorthand (`p`, `px`, `py`, `gap`, `bg`, `color`, ...), `semantics`, `on_click`, `on_event`, or `focusable`"
                ),
            ))
        }
    }
}
