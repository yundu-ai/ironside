//! Mobile & HarmonyOS dual-mode `Native View Island` lifecycle, occlusion, and focus coordinator
//! (ADR-0011 / ADR-0035 §3).

use std::collections::{BTreeMap, BTreeSet};

use ironside_core::geometry::{Insets, Rect};
use ironside_core::native_island::{
    IslandCompositionMode, IslandFocusDirective, IslandOcclusionRect, MobileIslandCommand,
    MobileIslandEvent, MobileIslandSpec, is_forbidden_webview_factory_kind,
};
use ironside_core::types::WidgetId;

#[derive(Debug, Clone, PartialEq)]
struct LiveMobileIsland {
    factory_kind: String,
    mode: IslandCompositionMode,
    frame: Rect<f32>,
    corner_radius: f32,
    scale_factor: f32,
    safe_area: Insets<f32>,
    external_texture_id: Option<u64>,
    desired_visible: bool,
    effective_visible: bool,
    occluded: bool,
    suspended: bool,
}

/// Platform-independent coordinator for iOS (`UIView`), Android (`FrameLayout`/`SurfaceControl`),
/// and HarmonyOS (ArkUI `Stack` + `NodeContainer`) hybrid `Native View Island` instances.
#[derive(Debug, Default)]
pub struct MobileNativeIslandCoordinator {
    live: BTreeMap<u64, LiveMobileIsland>,
    focused_island: Option<WidgetId>,
    in_background: bool,
    pending_commands: Vec<MobileIslandCommand>,
}

impl MobileNativeIslandCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn focused_island(&self) -> Option<WidgetId> {
        self.focused_island
    }

    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    pub fn is_in_background(&self) -> bool {
        self.in_background
    }

    /// Returns `false` while a native island holds focus so GPU text editing and `EditLease`
    /// ownership do not fight the native view.
    pub fn should_route_input_to_gpu(&self) -> bool {
        self.focused_island.is_none()
    }

    /// Drains all queued outbound [`MobileIslandCommand`]s to dispatch to the native platform shell.
    pub fn drain_commands(&mut self) -> Vec<MobileIslandCommand> {
        std::mem::take(&mut self.pending_commands)
    }

    /// Reconciles live mobile/HarmonyOS islands against `desired` specs and active overlay/modal
    /// occluders, enforcing the ADR-0035 §3 occlusion and zero-WebView contracts.
    ///
    /// Returns any rejected specs (e.g. forbidden WebView factory identifiers) along with the
    /// focus handoff directive if a focused island was hidden or unmounted.
    pub fn sync(
        &mut self,
        desired: &[MobileIslandSpec],
        modal_overlay_active: bool,
        occluders: &[IslandOcclusionRect],
    ) -> (Vec<WidgetId>, IslandFocusDirective) {
        let mut rejected = Vec::new();
        let mut valid_specs = Vec::with_capacity(desired.len());
        let mut desired_ids = BTreeSet::new();

        for spec in desired {
            if is_forbidden_webview_factory_kind(&spec.factory_kind) {
                rejected.push(spec.id);
                continue;
            }
            desired_ids.insert(spec.id.as_u64());
            valid_specs.push(spec);
        }

        let mut directive = IslandFocusDirective::None;
        let removed: Vec<u64> = self
            .live
            .keys()
            .copied()
            .filter(|id| !desired_ids.contains(id))
            .collect();
        for raw_id in removed {
            let id = WidgetId::new(raw_id);
            self.live.remove(&raw_id);
            if self.focused_island == Some(id) {
                self.focused_island = None;
                self.pending_commands.push(MobileIslandCommand::Blur { id });
                directive = IslandFocusDirective::BlurNativeIsland { island_id: id };
            }
            self.pending_commands
                .push(MobileIslandCommand::Unmount { id });
        }

        for spec in valid_specs {
            let raw_id = spec.id.as_u64();
            let matching_occluders =
                matching_occluders_for_island(spec, modal_overlay_active, occluders);
            // OverlayHost views sit above the GPU canvas, so any modal or intersecting overlay
            // triggers occlusion avoidance + temporary hide. TextureBacked views compose inside
            // RenderScene so GPU overlays/blur draw naturally above them without hiding.
            let occluded = spec.composition_mode == IslandCompositionMode::OverlayHost
                && (modal_overlay_active || !matching_occluders.is_empty());
            let effective_visible = spec.visible && !occluded && !self.in_background;

            let needs_recreate = self.live.get(&raw_id).is_some_and(|cur| {
                cur.factory_kind != spec.factory_kind || cur.mode != spec.composition_mode
            });
            if needs_recreate {
                if self.focused_island == Some(spec.id) {
                    self.focused_island = None;
                    self.pending_commands
                        .push(MobileIslandCommand::Blur { id: spec.id });
                    directive = IslandFocusDirective::BlurNativeIsland { island_id: spec.id };
                }
                self.live.remove(&raw_id);
                self.pending_commands
                    .push(MobileIslandCommand::Unmount { id: spec.id });
            }

            match self.live.get_mut(&raw_id) {
                None => {
                    self.pending_commands.push(MobileIslandCommand::Mount {
                        id: spec.id,
                        factory_kind: spec.factory_kind.clone(),
                        mode: spec.composition_mode,
                        frame: spec.frame,
                        corner_radius: spec.corner_radius,
                        scale_factor: spec.scale_factor,
                        safe_area: spec.safe_area,
                    });
                    if let Some(tex) = spec.external_texture_id {
                        self.pending_commands
                            .push(MobileIslandCommand::AttachExternalTexture {
                                id: spec.id,
                                texture_handle_id: tex,
                            });
                    }
                    if occluded {
                        self.pending_commands
                            .push(MobileIslandCommand::SetOcclusion {
                                id: spec.id,
                                occluded: true,
                                occluders: matching_occluders,
                            });
                    }
                    if !effective_visible {
                        self.pending_commands.push(MobileIslandCommand::SetVisible {
                            id: spec.id,
                            visible: false,
                        });
                    }
                    self.live.insert(
                        raw_id,
                        LiveMobileIsland {
                            factory_kind: spec.factory_kind.clone(),
                            mode: spec.composition_mode,
                            frame: spec.frame,
                            corner_radius: spec.corner_radius,
                            scale_factor: spec.scale_factor,
                            safe_area: spec.safe_area,
                            external_texture_id: spec.external_texture_id,
                            desired_visible: spec.visible,
                            effective_visible,
                            occluded,
                            suspended: self.in_background,
                        },
                    );
                }
                Some(entry) => {
                    if entry.frame != spec.frame
                        || (entry.corner_radius - spec.corner_radius).abs() > 1e-4
                        || (entry.scale_factor - spec.scale_factor).abs() > 1e-4
                        || entry.safe_area != spec.safe_area
                    {
                        entry.frame = spec.frame;
                        entry.corner_radius = spec.corner_radius;
                        entry.scale_factor = spec.scale_factor;
                        entry.safe_area = spec.safe_area;
                        self.pending_commands
                            .push(MobileIslandCommand::UpdateGeometry {
                                id: spec.id,
                                frame: spec.frame,
                                corner_radius: spec.corner_radius,
                                scale_factor: spec.scale_factor,
                                safe_area: spec.safe_area,
                            });
                    }
                    if entry.external_texture_id != spec.external_texture_id {
                        entry.external_texture_id = spec.external_texture_id;
                        if let Some(tex) = spec.external_texture_id {
                            self.pending_commands.push(
                                MobileIslandCommand::AttachExternalTexture {
                                    id: spec.id,
                                    texture_handle_id: tex,
                                },
                            );
                        }
                    }
                    if entry.occluded != occluded {
                        entry.occluded = occluded;
                        self.pending_commands
                            .push(MobileIslandCommand::SetOcclusion {
                                id: spec.id,
                                occluded,
                                occluders: matching_occluders,
                            });
                    }
                    entry.desired_visible = spec.visible;
                    if entry.effective_visible != effective_visible {
                        entry.effective_visible = effective_visible;
                        if !effective_visible && self.focused_island == Some(spec.id) {
                            self.focused_island = None;
                            self.pending_commands
                                .push(MobileIslandCommand::Blur { id: spec.id });
                            directive =
                                IslandFocusDirective::BlurNativeIsland { island_id: spec.id };
                        }
                        self.pending_commands.push(MobileIslandCommand::SetVisible {
                            id: spec.id,
                            visible: effective_visible,
                        });
                    }
                }
            }
        }

        (rejected, directive)
    }

    /// Processes an inbound native island event and returns the required GPU focus / `EditLease`
    /// handoff directive.
    pub fn handle_event(&mut self, event: MobileIslandEvent) -> IslandFocusDirective {
        match event {
            MobileIslandEvent::Focused { id } | MobileIslandEvent::TouchEntered { id } => {
                if !self.live.contains_key(&id.as_u64()) {
                    return IslandFocusDirective::None;
                }
                if let Some(prev) = self.focused_island
                    && prev != id
                {
                    self.pending_commands
                        .push(MobileIslandCommand::Blur { id: prev });
                }
                self.focused_island = Some(id);
                IslandFocusDirective::ReleaseGpuFocusAndEditLease { island_id: id }
            }
            MobileIslandEvent::Blurred { id } => {
                if self.focused_island == Some(id) {
                    self.focused_island = None;
                }
                IslandFocusDirective::None
            }
            MobileIslandEvent::TouchExited { .. } => self.on_gpu_surface_touch(),
            MobileIslandEvent::ExternalTextureReady {
                id,
                texture_handle_id,
            } => {
                if let Some(entry) = self.live.get_mut(&id.as_u64()) {
                    entry.external_texture_id = Some(texture_handle_id);
                }
                IslandFocusDirective::None
            }
            MobileIslandEvent::HostError { .. } => IslandFocusDirective::None,
        }
    }

    /// Invoked when the user taps outside native islands on GPU UI: forces the focused native
    /// view to resign first responder / clear focus cleanly.
    pub fn on_gpu_surface_touch(&mut self) -> IslandFocusDirective {
        if let Some(id) = self.focused_island.take() {
            self.pending_commands.push(MobileIslandCommand::Blur { id });
            IslandFocusDirective::BlurNativeIsland { island_id: id }
        } else {
            IslandFocusDirective::None
        }
    }

    /// Suspends all live native islands when the mobile app enters background, releasing focus and
    /// preventing background GPU/native leaks.
    pub fn on_background(&mut self) -> IslandFocusDirective {
        self.in_background = true;
        let directive = self.on_gpu_surface_touch();
        for (&raw_id, entry) in &mut self.live {
            let id = WidgetId::new(raw_id);
            if !entry.suspended {
                entry.suspended = true;
                if entry.effective_visible {
                    entry.effective_visible = false;
                    self.pending_commands
                        .push(MobileIslandCommand::SetVisible { id, visible: false });
                }
                self.pending_commands
                    .push(MobileIslandCommand::SuspendBackground { id });
            }
        }
        directive
    }

    /// Restores visibility for non-occluded islands when returning to foreground.
    pub fn on_foreground(&mut self) {
        self.in_background = false;
        for (&raw_id, entry) in &mut self.live {
            let id = WidgetId::new(raw_id);
            entry.suspended = false;
            let visible = entry.desired_visible && !entry.occluded;
            if entry.effective_visible != visible {
                entry.effective_visible = visible;
                self.pending_commands
                    .push(MobileIslandCommand::SetVisible { id, visible });
            }
        }
    }

    /// Explicitly unmounts and destroys every live island (deterministic teardown).
    pub fn unmount_all(&mut self) {
        let _ = self.on_gpu_surface_touch();
        let ids: Vec<u64> = self.live.keys().copied().collect();
        self.live.clear();
        for raw_id in ids {
            self.pending_commands.push(MobileIslandCommand::Unmount {
                id: WidgetId::new(raw_id),
            });
        }
    }
}

impl Drop for MobileNativeIslandCoordinator {
    fn drop(&mut self) {
        self.unmount_all();
    }
}

fn matching_occluders_for_island(
    spec: &MobileIslandSpec,
    modal_overlay_active: bool,
    occluders: &[IslandOcclusionRect],
) -> Vec<IslandOcclusionRect> {
    if modal_overlay_active {
        return occluders.to_vec();
    }
    occluders
        .iter()
        .filter(|occ| occ.is_modal || rects_intersect(spec.frame, occ.rect))
        .cloned()
        .collect()
}

fn rects_intersect(a: Rect<f32>, b: Rect<f32>) -> bool {
    let a_right = a.x + a.width.max(0.0);
    let a_bottom = a.y + a.height.max(0.0);
    let b_right = b.x + b.width.max(0.0);
    let b_bottom = b.y + b.height.max(0.0);
    a.x < b_right && a_right > b.x && a.y < b_bottom && a_bottom > b.y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_mode_hides_on_modal_approval_while_texture_mode_stays_visible() {
        let mut coord = MobileNativeIslandCoordinator::new();
        let map_id = WidgetId::new(10);
        let cam_id = WidgetId::new(11);
        let specs = vec![
            MobileIslandSpec::overlay(map_id, "map", Rect::new(0.0, 100.0, 300.0, 200.0)),
            MobileIslandSpec::texture_backed(
                cam_id,
                "camera_preview",
                Rect::new(0.0, 320.0, 300.0, 200.0),
                99,
            ),
        ];

        let (rejected, _) = coord.sync(&specs, false, &[]);
        assert!(rejected.is_empty());
        assert_eq!(coord.live_count(), 2);
        let _ = coord.drain_commands();

        // Focus map island -> GPU focus & EditLease must be released.
        assert_eq!(
            coord.handle_event(MobileIslandEvent::Focused { id: map_id }),
            IslandFocusDirective::ReleaseGpuFocusAndEditLease { island_id: map_id }
        );
        assert!(!coord.should_route_input_to_gpu());

        // Approval modal opens -> OverlayHost map is occluded/hidden & blurred,
        // while TextureBacked camera continues composing inside RenderScene.
        let occ = vec![IslandOcclusionRect {
            rect: Rect::new(40.0, 140.0, 220.0, 120.0),
            is_modal: true,
            reason: "approval".to_string(),
        }];
        let (_, dir) = coord.sync(&specs, true, &occ);
        assert_eq!(
            dir,
            IslandFocusDirective::BlurNativeIsland { island_id: map_id }
        );
        let cmds = coord.drain_commands();
        assert!(cmds.iter().any(|c| matches!(
            c,
            MobileIslandCommand::SetOcclusion { id, occluded: true, .. } if *id == map_id
        )));
        assert!(cmds.iter().any(|c| matches!(
            c,
            MobileIslandCommand::SetVisible { id, visible: false } if *id == map_id
        )));
        assert!(!cmds.iter().any(|c| matches!(
            c,
            MobileIslandCommand::SetVisible { id, visible: false } if *id == cam_id
        )));

        // Background & unmount clean up completely without leaking live islands.
        let _ = coord.on_background();
        assert!(coord.is_in_background());
        coord.on_foreground();
        assert!(!coord.is_in_background());
        coord.unmount_all();
        assert_eq!(coord.live_count(), 0);
        let teardown = coord.drain_commands();
        assert_eq!(
            teardown
                .iter()
                .filter(|c| matches!(c, MobileIslandCommand::Unmount { .. }))
                .count(),
            2
        );
    }

    #[test]
    fn rejects_forbidden_webview_factory_kinds_and_blurs_on_gpu_touch() {
        let mut coord = MobileNativeIslandCoordinator::new();
        let bad_id = WidgetId::new(1);
        let good_id = WidgetId::new(2);
        let specs = vec![
            MobileIslandSpec::overlay(bad_id, "WKWebView", Rect::new(0.0, 0.0, 100.0, 100.0)),
            MobileIslandSpec::overlay(good_id, "map", Rect::new(0.0, 0.0, 100.0, 100.0)),
        ];
        let (rejected, _) = coord.sync(&specs, false, &[]);
        assert_eq!(rejected, vec![bad_id]);
        assert_eq!(coord.live_count(), 1);
        let _ = coord.drain_commands();

        let _ = coord.handle_event(MobileIslandEvent::TouchEntered { id: good_id });
        assert_eq!(coord.focused_island(), Some(good_id));
        assert_eq!(
            coord.on_gpu_surface_touch(),
            IslandFocusDirective::BlurNativeIsland { island_id: good_id }
        );
        assert_eq!(coord.focused_island(), None);
        assert!(coord.should_route_input_to_gpu());
    }
}
