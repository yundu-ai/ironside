//! Zero-WebView native in-feed ad slot backed by Ironside's `Native View Island` protocol.
//!
//! When `.native()` is enabled, the node advertises a `"native_ad_slot"` island marker so
//! mobile/desktop hosts can mount a real OS native ad view (e.g. AdMob `GADNativeAdView`)
//! over the measured geometry while seamlessly keeping the deterministic GPU House-Ad
//! `fallback` visible whenever offline, unfilled, or rendered headlessly.

use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::native_island::is_forbidden_webview_factory_kind;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style};

/// Canonical `MobileIslandSpec::factory_kind` registered by native ad hosts.
pub const NATIVE_AD_FACTORY_KIND: &str = "native_ad_slot";

type FallbackBuilder = Rc<dyn Fn() -> WidgetNode>;

/// Zero-WebView native ad container with deterministic GPU House-Ad fallback.
pub struct NativeAdSlot {
    placement_id: String,
    fallback: FallbackBuilder,
    min_height: f32,
    corner_radius: f32,
    use_native: bool,
    semantic_key: Option<SemanticKey>,
}

impl NativeAdSlot {
    pub fn new(
        placement_id: impl Into<String>,
        fallback: impl Fn() -> WidgetNode + 'static,
    ) -> Self {
        Self {
            placement_id: placement_id.into(),
            fallback: Rc::new(fallback),
            min_height: 96.0,
            corner_radius: 16.0,
            use_native: false,
            semantic_key: None,
        }
    }

    pub fn min_height(mut self, height: f32) -> Self {
        self.min_height = height.max(48.0);
        self
    }

    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.corner_radius = radius.max(0.0);
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    /// Opts into OS-native ad SDK view mounting via `Native View Island` (`native_ad_slot`).
    pub fn native(mut self) -> Self {
        debug_assert!(!is_forbidden_webview_factory_kind(NATIVE_AD_FACTORY_KIND));
        self.use_native = true;
        self
    }

    pub const fn is_native(&self) -> bool {
        self.use_native
    }

    pub fn placement_id(&self) -> &str {
        &self.placement_id
    }
}

impl Component for NativeAdSlot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let key = self.semantic_key.clone().unwrap_or_else(|| {
            SemanticKey::new(format!("native/ad_slot/{}", self.placement_id))
                .unwrap_or_else(|_| SemanticKey::new("native/ad_slot").expect("valid fallback key"))
        });

        let mut semantics = WidgetSemantics::new(key, SemanticRole::Section)
            .with_label(format!("native_ad_slot:{}", self.placement_id));
        if self.use_native {
            semantics = semantics.with_value(format!(
                "island={NATIVE_AD_FACTORY_KIND};placement={}",
                self.placement_id
            ));
        }

        WidgetNode::container(vec![(self.fallback)()])
            .semantics(semantics)
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    cross_align: FlexAlign::Stretch,
                    gap: 0.0,
                    ..FlexLayout::default()
                })),
                min_height: Some(self.min_height),
                corner_radius: Some(self.corner_radius),
                width_percent: Some(100.0),
                ..Style::empty()
            })
    }
}
