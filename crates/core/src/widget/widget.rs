use std::sync::Arc;

use crate::component::{OverlaySpec, WidgetSemantics};
use crate::rich_text::TextSpan;
use crate::scene::ImageId;
use crate::semantic::{SemanticKey, VectorGraphicData};
use crate::style::Style;
use crate::types::WidgetId;

#[derive(Debug, Clone, PartialEq)]
pub enum WidgetKind {
    Empty,
    Text(String),
    RichText(Vec<TextSpan>),
    Container,
    Placeholder {
        key: String,
    },
    Image {
        image_id: ImageId,
        alt_text: Option<String>,
    },
    VectorGraphic(Arc<VectorGraphicData>),
    /// Component wrapper node whose child is a nested component widget.
    Component,
    /// Declarative overlay node lifted into the runtime overlay stack.
    Overlay(OverlaySpec),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    id: WidgetId,
    parent: Option<WidgetId>,
    kind: WidgetKind,
    children: Vec<WidgetId>,
    style: Option<Style>,
    semantics: Option<Box<WidgetSemantics>>,
    semantic_key: Option<SemanticKey>,
}

impl Widget {
    pub fn new(
        id: WidgetId,
        parent: Option<WidgetId>,
        kind: WidgetKind,
        children: Vec<WidgetId>,
    ) -> Self {
        Self {
            id,
            parent,
            kind,
            children,
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    pub fn with_style(mut self, style: Option<Style>) -> Self {
        self.style = style;
        self
    }

    pub fn with_semantics(mut self, semantics: Option<Box<WidgetSemantics>>) -> Self {
        self.semantics = semantics;
        self
    }

    pub fn with_semantic_key(mut self, semantic_key: Option<SemanticKey>) -> Self {
        self.semantic_key = semantic_key;
        self
    }

    pub fn id(&self) -> WidgetId {
        self.id
    }

    pub fn parent(&self) -> Option<WidgetId> {
        self.parent
    }

    pub fn kind(&self) -> &WidgetKind {
        &self.kind
    }

    /// Returns child widget IDs in declaration order.
    pub fn children(&self) -> &[WidgetId] {
        &self.children
    }

    pub fn style(&self) -> Option<&Style> {
        self.style.as_ref()
    }

    pub fn semantics(&self) -> Option<&WidgetSemantics> {
        self.semantics.as_deref()
    }

    pub fn semantic_key(&self) -> Option<&SemanticKey> {
        self.semantic_key.as_ref()
    }
}
