use proc_macro2::Span;
use syn::parse::{Parse, ParseStream};
use syn::token::Brace;
use syn::{Expr, Ident, Pat, Result, Token, braced, parenthesized};

pub(crate) enum UiNode {
    Empty,
    Text {
        expr: Expr,
        attrs: Vec<UiAttr>,
    },
    Placeholder {
        expr: Expr,
        attrs: Vec<UiAttr>,
    },
    Component {
        expr: Expr,
        attrs: Vec<UiAttr>,
    },
    KeyedComponent {
        key: Expr,
        expr: Expr,
        attrs: Vec<UiAttr>,
    },
    Container {
        attrs: Vec<UiAttr>,
        children: Vec<UiChild>,
    },
    NodeExpr(Expr),
}

pub(crate) enum UiAttr {
    Style(Expr),
    Semantics(Expr),
    OnEvent { ctx: Ident, handler: Expr },
    Focusable { ctx: Ident, value: Expr },
}

pub(crate) enum UiChild {
    Node(UiNode),
    If {
        cond: Expr,
        then_branch: Vec<UiChild>,
        else_branch: Vec<UiChild>,
    },
    For {
        pat: Pat,
        iter: Expr,
        body: Vec<UiChild>,
    },
}

impl Parse for UiNode {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        if input.peek(syn::token::Paren) {
            let content;
            parenthesized!(content in input);
            let expr: Expr = content.parse()?;
            return Ok(Self::NodeExpr(expr));
        }

        let ident: Ident = input.parse()?;
        let name = ident.to_string();
        match name.as_str() {
            "empty" => Ok(Self::Empty),
            "text" => {
                let expr = parse_single_paren_expr(input, ident.span())?;
                let attrs = parse_optional_attr_block(input)?;
                Ok(Self::Text { expr, attrs })
            }
            "placeholder" => {
                let expr = parse_single_paren_expr(input, ident.span())?;
                let attrs = parse_optional_attr_block(input)?;
                Ok(Self::Placeholder { expr, attrs })
            }
            "component" => {
                let expr = parse_single_paren_expr(input, ident.span())?;
                let attrs = parse_optional_attr_block(input)?;
                Ok(Self::Component { expr, attrs })
            }
            "keyed_component" => {
                if !input.peek(syn::token::Paren) {
                    return Err(syn::Error::new(
                        ident.span(),
                        "expected `keyed_component(key, component)`",
                    ));
                }
                let content;
                parenthesized!(content in input);
                let key: Expr = content.parse()?;
                let _comma: Token![,] = content.parse()?;
                let expr: Expr = content.parse()?;
                if content.peek(Token![,]) {
                    let _: Token![,] = content.parse()?;
                }
                if !content.is_empty() {
                    return Err(content.error("unexpected extra arguments in `keyed_component`"));
                }
                let attrs = parse_optional_attr_block(input)?;
                Ok(Self::KeyedComponent { key, expr, attrs })
            }
            "container" => {
                let content;
                braced!(content in input);
                let (attrs, children) = parse_block_items(&content, true)?;
                Ok(Self::Container { attrs, children })
            }
            other => Err(syn::Error::new(
                ident.span(),
                format!(
                    "unknown `ui!` element `{other}`; expected one of `container`, `text`, `empty`, `placeholder`, `component`, `keyed_component`, or `(node_expr)`"
                ),
            )),
        }
    }
}

fn parse_single_paren_expr(input: ParseStream<'_>, span: Span) -> Result<Expr> {
    if !input.peek(syn::token::Paren) {
        return Err(syn::Error::new(
            span,
            "expected parenthesized argument `(expr)`",
        ));
    }
    let content;
    parenthesized!(content in input);
    let expr: Expr = content.parse()?;
    if !content.is_empty() {
        return Err(content.error("unexpected tokens after expression"));
    }
    Ok(expr)
}

fn parse_optional_attr_block(input: ParseStream<'_>) -> Result<Vec<UiAttr>> {
    if !input.peek(Brace) {
        return Ok(Vec::new());
    }
    let content;
    braced!(content in input);
    let (attrs, _) = parse_block_items(&content, false)?;
    Ok(attrs)
}

fn parse_block_items(
    input: ParseStream<'_>,
    allow_children: bool,
) -> Result<(Vec<UiAttr>, Vec<UiChild>)> {
    let mut attrs = Vec::new();
    let mut children = Vec::new();

    while !input.is_empty() {
        if input.peek(Token![if]) {
            if !allow_children {
                return Err(
                    input.error("child control flow is only allowed inside `container { ... }`")
                );
            }
            children.push(parse_if_child(input)?);
            let _ = input.parse::<Option<Token![,]>>()?;
            continue;
        }
        if input.peek(Token![for]) {
            if !allow_children {
                return Err(
                    input.error("child control flow is only allowed inside `container { ... }`")
                );
            }
            children.push(parse_for_child(input)?);
            let _ = input.parse::<Option<Token![,]>>()?;
            continue;
        }

        if is_attr_ahead(input) {
            attrs.push(parse_attr(input)?);
            let _ = input.parse::<Option<Token![,]>>()?;
            continue;
        }

        if !allow_children {
            return Err(input.error(
                "expected attribute (`style: ...`, `semantics: ...`, `on_event(ctx): ...`, or `focusable(ctx): ...`)",
            ));
        }

        let node: UiNode = input.parse()?;
        children.push(UiChild::Node(node));
        let _ = input.parse::<Option<Token![,]>>()?;
    }

    Ok((attrs, children))
}

fn is_attr_ahead(input: ParseStream<'_>) -> bool {
    if input.peek(Ident) && input.peek2(Token![:]) {
        return true;
    }
    if input.peek(Ident) && input.peek2(syn::token::Paren) {
        let fork = input.fork();
        let Ok(ident) = fork.parse::<Ident>() else {
            return false;
        };
        let name = ident.to_string();
        if (name == "on_event" || name == "focusable") && fork.peek(syn::token::Paren) {
            let _ = fork.parse::<proc_macro2::Group>();
            return fork.peek(Token![:]);
        }
    }
    false
}

fn parse_attr(input: ParseStream<'_>) -> Result<UiAttr> {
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
            let content;
            parenthesized!(content in input);
            let ctx: Ident = content.parse()?;
            let _: Token![:] = input.parse()?;
            let handler: Expr = input.parse()?;
            Ok(UiAttr::OnEvent { ctx, handler })
        }
        "focusable" => {
            let content;
            parenthesized!(content in input);
            let ctx: Ident = content.parse()?;
            let _: Token![:] = input.parse()?;
            let value: Expr = input.parse()?;
            Ok(UiAttr::Focusable { ctx, value })
        }
        other => Err(syn::Error::new(
            ident.span(),
            format!(
                "unknown `ui!` attribute `{other}`; expected `style`, `semantics`, `on_event(ctx)`, or `focusable(ctx)`"
            ),
        )),
    }
}

fn parse_if_child(input: ParseStream<'_>) -> Result<UiChild> {
    let _: Token![if] = input.parse()?;
    let cond = Expr::parse_without_eager_brace(input)?;
    let then_content;
    braced!(then_content in input);
    let (_, then_branch) = parse_block_items(&then_content, true)?;

    let else_branch = if input.peek(Token![else]) {
        let _: Token![else] = input.parse()?;
        if input.peek(Token![if]) {
            vec![parse_if_child(input)?]
        } else {
            let else_content;
            braced!(else_content in input);
            let (_, items) = parse_block_items(&else_content, true)?;
            items
        }
    } else {
        Vec::new()
    };

    Ok(UiChild::If {
        cond,
        then_branch,
        else_branch,
    })
}

fn parse_for_child(input: ParseStream<'_>) -> Result<UiChild> {
    let _: Token![for] = input.parse()?;
    let pat = Pat::parse_single(input)?;
    let _: Token![in] = input.parse()?;
    let iter = Expr::parse_without_eager_brace(input)?;
    let body_content;
    braced!(body_content in input);
    let (_, body) = parse_block_items(&body_content, true)?;
    Ok(UiChild::For { pat, iter, body })
}
