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
    RichText {
        expr: Expr,
        attrs: Vec<UiAttr>,
    },
    Image {
        id: Expr,
        alt: Option<Expr>,
        attrs: Vec<UiAttr>,
    },
    VectorGraphic {
        expr: Expr,
        attrs: Vec<UiAttr>,
    },
    Overlay {
        spec: Expr,
        child: Box<UiNode>,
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
    Row {
        attrs: Vec<UiAttr>,
        children: Vec<UiChild>,
    },
    Col {
        attrs: Vec<UiAttr>,
        children: Vec<UiChild>,
    },
    Stack {
        attrs: Vec<UiAttr>,
        children: Vec<UiChild>,
    },
    Spacer {
        size: Option<Expr>,
        attrs: Vec<UiAttr>,
    },
    NodeExpr(Expr),
}

pub(crate) use crate::shorthand::StyleShorthand;

pub(crate) enum UiAttr {
    StyleShorthand(StyleShorthand),
    Style(Expr),
    Semantics(Expr),
    OnEvent { ctx: Option<Ident>, handler: Expr },
    OnClick { handler: Expr },
    Focusable { ctx: Option<Ident>, value: Expr },
}

pub(crate) struct MatchArm {
    pub(crate) pat: Pat,
    pub(crate) guard: Option<Expr>,
    pub(crate) body: Vec<UiChild>,
}

pub(crate) enum UiChild {
    Node(UiNode),
    If {
        cond: Expr,
        then_branch: Vec<UiChild>,
        else_branch: Vec<UiChild>,
    },
    IfLet {
        pat: Pat,
        expr: Expr,
        then_branch: Vec<UiChild>,
        else_branch: Vec<UiChild>,
    },
    Match {
        expr: Expr,
        arms: Vec<MatchArm>,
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
            "rich_text" => {
                let expr = parse_single_paren_expr(input, ident.span())?;
                let attrs = parse_optional_attr_block(input)?;
                Ok(Self::RichText { expr, attrs })
            }
            "vector_graphic" => {
                let expr = parse_single_paren_expr(input, ident.span())?;
                let attrs = parse_optional_attr_block(input)?;
                Ok(Self::VectorGraphic { expr, attrs })
            }
            "image" => {
                if !input.peek(syn::token::Paren) {
                    return Err(syn::Error::new(
                        ident.span(),
                        "expected `image(id)` or `image(id, alt)`",
                    ));
                }
                let content;
                parenthesized!(content in input);
                let id: Expr = content.parse()?;
                let alt = if content.peek(Token![,]) {
                    let _: Token![,] = content.parse()?;
                    if content.is_empty() {
                        None
                    } else {
                        let expr: Expr = content.parse()?;
                        let _ = content.parse::<Option<Token![,]>>()?;
                        Some(expr)
                    }
                } else {
                    None
                };
                if !content.is_empty() {
                    return Err(content.error("unexpected extra arguments in `image`"));
                }
                let attrs = parse_optional_attr_block(input)?;
                Ok(Self::Image { id, alt, attrs })
            }
            "overlay" => {
                let spec = parse_single_paren_expr(input, ident.span())?;
                let content;
                braced!(content in input);
                let (attrs, mut children) = parse_block_items(&content, true)?;
                if children.len() != 1 {
                    return Err(syn::Error::new(
                        ident.span(),
                        "`overlay(spec) { ... }` expects exactly one child node",
                    ));
                }
                let UiChild::Node(child) = children.remove(0) else {
                    return Err(syn::Error::new(
                        ident.span(),
                        "`overlay(spec) { ... }` child must be a widget node",
                    ));
                };
                Ok(Self::Overlay {
                    spec,
                    child: Box::new(child),
                    attrs,
                })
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
            "row" => {
                let content;
                braced!(content in input);
                let (attrs, children) = parse_block_items(&content, true)?;
                Ok(Self::Row { attrs, children })
            }
            "col" => {
                let content;
                braced!(content in input);
                let (attrs, children) = parse_block_items(&content, true)?;
                Ok(Self::Col { attrs, children })
            }
            "stack" => {
                let content;
                braced!(content in input);
                let (attrs, children) = parse_block_items(&content, true)?;
                Ok(Self::Stack { attrs, children })
            }
            "spacer" => {
                let size = if input.peek(syn::token::Paren) {
                    Some(parse_single_paren_expr(input, ident.span())?)
                } else {
                    None
                };
                let attrs = parse_optional_attr_block(input)?;
                Ok(Self::Spacer { size, attrs })
            }
            other => Err(syn::Error::new(
                ident.span(),
                format!(
                    "unknown `ui!` element `{other}`; expected one of `container`, `row`, `col`, `stack`, `spacer`, `text`, `rich_text`, `image`, `vector_graphic`, `overlay`, `empty`, `placeholder`, `component`, `keyed_component`, or `(node_expr)`"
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
        if input.peek(Token![match]) {
            if !allow_children {
                return Err(
                    input.error("child control flow is only allowed inside `container { ... }`")
                );
            }
            children.push(parse_match_child(input)?);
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
            attrs.push(crate::shorthand::parse_attr(input)?);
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

fn parse_if_child(input: ParseStream<'_>) -> Result<UiChild> {
    let _: Token![if] = input.parse()?;
    if input.peek(Token![let]) {
        let _: Token![let] = input.parse()?;
        let pat = Pat::parse_multi(input)?;
        let _: Token![=] = input.parse()?;
        let expr = Expr::parse_without_eager_brace(input)?;
        let then_content;
        braced!(then_content in input);
        let (_, then_branch) = parse_block_items(&then_content, true)?;
        let else_branch = parse_optional_else(input)?;
        return Ok(UiChild::IfLet {
            pat,
            expr,
            then_branch,
            else_branch,
        });
    }

    let cond = Expr::parse_without_eager_brace(input)?;
    let then_content;
    braced!(then_content in input);
    let (_, then_branch) = parse_block_items(&then_content, true)?;
    let else_branch = parse_optional_else(input)?;

    Ok(UiChild::If {
        cond,
        then_branch,
        else_branch,
    })
}

fn parse_optional_else(input: ParseStream<'_>) -> Result<Vec<UiChild>> {
    if !input.peek(Token![else]) {
        return Ok(Vec::new());
    }
    let _: Token![else] = input.parse()?;
    if input.peek(Token![if]) {
        Ok(vec![parse_if_child(input)?])
    } else {
        let else_content;
        braced!(else_content in input);
        let (_, items) = parse_block_items(&else_content, true)?;
        Ok(items)
    }
}

fn parse_match_child(input: ParseStream<'_>) -> Result<UiChild> {
    let _: Token![match] = input.parse()?;
    let expr = Expr::parse_without_eager_brace(input)?;
    let body_content;
    braced!(body_content in input);
    let mut arms = Vec::new();
    while !body_content.is_empty() {
        let pat = Pat::parse_multi(&body_content)?;
        let guard = if body_content.peek(Token![if]) {
            let _: Token![if] = body_content.parse()?;
            Some(body_content.parse::<Expr>()?)
        } else {
            None
        };
        let _: Token![=>] = body_content.parse()?;
        let body = if body_content.peek(Brace) {
            let arm_content;
            braced!(arm_content in body_content);
            let (_, items) = parse_block_items(&arm_content, true)?;
            items
        } else {
            vec![UiChild::Node(body_content.parse::<UiNode>()?)]
        };
        let _ = body_content.parse::<Option<Token![,]>>()?;
        arms.push(MatchArm { pat, guard, body });
    }
    Ok(UiChild::Match { expr, arms })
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
