//! WHATWG Fullscreen API §2–§5 WPT-grade conformance vectors
//! (Option A `#[ignore = "spec gap: ..."]` table-driven matrices).
//!
//! Specification: <https://fullscreen.spec.whatwg.org/>

/// WHATWG Fullscreen §3 `FullscreenOptions` / `FullscreenNavigationUI` enum parsing
/// and `Element.requestFullscreen(options)` `fullscreen element ready check` preconditions:
/// connected, active document, `"fullscreen"` permissions policy, transient user activation,
/// element namespace (HTML / SVG `<svg>` / MathML `<math>`), and `<dialog>` / popover conflicts.
#[test]
#[ignore = "spec gap: WHATWG Fullscreen §2/§3 — Element.requestFullscreen(options), FullscreenNavigationUI enum, and fullscreen element ready check are not implemented"]
fn whatwg_2_3_request_fullscreen_options_and_ready_check() {
    #[derive(Debug)]
    struct NavUiCase(
        &'static str,
        Option<&'static str>,
        Result<&'static str, &'static str>,
    );

    // flags = [connected, active_doc, policy_allowed, transient_activation, open_popover]
    #[derive(Debug)]
    struct ReadyCheckCase {
        name: &'static str,
        ns: &'static str,
        tag: &'static str,
        flags: [bool; 5],
        expected: Result<&'static str, &'static str>,
        event: &'static str,
    }

    const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
    const SVG_NS: &str = "http://www.w3.org/2000/svg";
    const MATHML_NS: &str = "http://www.w3.org/1998/Math/MathML";

    let nav_ui_cases: &[NavUiCase] = &[
        NavUiCase("omitted options defaults to auto", None, Ok("auto")),
        NavUiCase("explicit auto", Some("auto"), Ok("auto")),
        NavUiCase("explicit hide", Some("hide"), Ok("hide")),
        NavUiCase("explicit show", Some("show"), Ok("show")),
        NavUiCase(
            "uppercase Hide rejected by WebIDL enum",
            Some("Hide"),
            Err("TypeError"),
        ),
        NavUiCase(
            "empty string rejected by WebIDL enum",
            Some(""),
            Err("TypeError"),
        ),
        NavUiCase(
            "unknown enum value rejected",
            Some("minimal"),
            Err("TypeError"),
        ),
    ];

    let ready_cases: &[ReadyCheckCase] = &[
        ReadyCheckCase {
            name: "connected HTML <div> with policy + transient activation succeeds",
            ns: HTML_NS,
            tag: "div",
            flags: [true, true, true, true, false],
            expected: Ok("resolved"),
            event: "fullscreenchange",
        },
        ReadyCheckCase {
            name: "connected SVG <svg> root succeeds",
            ns: SVG_NS,
            tag: "svg",
            flags: [true, true, true, true, false],
            expected: Ok("resolved"),
            event: "fullscreenchange",
        },
        ReadyCheckCase {
            name: "connected MathML <math> root succeeds",
            ns: MATHML_NS,
            tag: "math",
            flags: [true, true, true, true, false],
            expected: Ok("resolved"),
            event: "fullscreenchange",
        },
        ReadyCheckCase {
            name: "disconnected element fails ready check -> TypeError",
            ns: HTML_NS,
            tag: "div",
            flags: [false, true, true, true, false],
            expected: Err("TypeError"),
            event: "fullscreenerror",
        },
        ReadyCheckCase {
            name: "inactive document fails ready check -> TypeError",
            ns: HTML_NS,
            tag: "div",
            flags: [true, false, true, true, false],
            expected: Err("TypeError"),
            event: "fullscreenerror",
        },
        ReadyCheckCase {
            name: "disallowed by fullscreen permissions policy (fullscreenEnabled=false)",
            ns: HTML_NS,
            tag: "div",
            flags: [true, true, false, true, false],
            expected: Err("TypeError"),
            event: "fullscreenerror",
        },
        ReadyCheckCase {
            name: "missing transient user activation -> TypeError",
            ns: HTML_NS,
            tag: "div",
            flags: [true, true, true, false, false],
            expected: Err("TypeError"),
            event: "fullscreenerror",
        },
        ReadyCheckCase {
            name: "SVG non-root <rect> fails namespace/localName check -> TypeError",
            ns: SVG_NS,
            tag: "rect",
            flags: [true, true, true, true, false],
            expected: Err("TypeError"),
            event: "fullscreenerror",
        },
        ReadyCheckCase {
            name: "MathML non-root <mrow> fails namespace/localName check -> TypeError",
            ns: MATHML_NS,
            tag: "mrow",
            flags: [true, true, true, true, false],
            expected: Err("TypeError"),
            event: "fullscreenerror",
        },
        ReadyCheckCase {
            name: "custom XML namespace element rejected -> TypeError",
            ns: "https://example.invalid/ns",
            tag: "panel",
            flags: [true, true, true, true, false],
            expected: Err("TypeError"),
            event: "fullscreenerror",
        },
        ReadyCheckCase {
            name: "HTML <dialog> element rejected -> TypeError",
            ns: HTML_NS,
            tag: "dialog",
            flags: [true, true, true, true, false],
            expected: Err("TypeError"),
            event: "fullscreenerror",
        },
        ReadyCheckCase {
            name: "element in open popover state rejected -> TypeError",
            ns: HTML_NS,
            tag: "div",
            flags: [true, true, true, true, true],
            expected: Err("TypeError"),
            event: "fullscreenerror",
        },
    ];

    if let (Some(n), Some(r)) = (nav_ui_cases.first(), ready_cases.first()) {
        let _ = (
            n.0, n.1, n.2, r.name, r.ns, r.tag, r.flags, r.expected, r.event,
        );
        unimplemented!(
            "spec gap: WHATWG Fullscreen §2/§3 requestFullscreen matrix ({} navUI + {} ready-check vectors)",
            nav_ui_cases.len(),
            ready_cases.len(),
        );
    }
}

/// WHATWG Fullscreen §2 & §5: Top-layer stack ordering, `Document.fullscreenElement` /
/// `ShadowRoot.fullscreenElement` retargeting across open/closed/nested shadow trees,
/// `::backdrop` pseudo-element paint order, and `:fullscreen` pseudo-class matching.
#[test]
#[ignore = "spec gap: WHATWG Fullscreen §2/§5 — top-layer stack, ShadowRoot.fullscreenElement retargeting, ::backdrop ordering, and :fullscreen pseudo-class are not implemented"]
fn whatwg_2_5_top_layer_stack_shadow_retargeting_and_pseudos() {
    #[derive(Debug)]
    struct TopLayerStep {
        action: &'static str,
        top_layer_stack: &'static [&'static str],
        doc_fullscreen_element: Option<&'static str>,
        backdrop_paint_order: &'static [&'static str],
        matches_fullscreen_pseudo: &'static [&'static str],
    }

    #[derive(Debug)]
    struct ShadowRetargetCase {
        name: &'static str,
        target_path: &'static str,
        doc_fullscreen_element: Option<&'static str>,
        outer_shadow_element: Option<&'static str>,
        inner_shadow_element: Option<&'static str>,
        sibling_shadow_element: Option<&'static str>,
    }

    let stack_steps: &[TopLayerStep] = &[
        TopLayerStep {
            action: "initial state before fullscreen",
            top_layer_stack: &[],
            doc_fullscreen_element: None,
            backdrop_paint_order: &[],
            matches_fullscreen_pseudo: &[],
        },
        TopLayerStep {
            action: "outer.requestFullscreen({ navigationUI: 'hide' })",
            top_layer_stack: &["outer"],
            doc_fullscreen_element: Some("outer"),
            backdrop_paint_order: &["outer::backdrop", "outer"],
            matches_fullscreen_pseudo: &["outer"],
        },
        TopLayerStep {
            action: "nested inner.requestFullscreen({ navigationUI: 'hide' }) pushes onto top layer",
            top_layer_stack: &["outer", "inner"],
            doc_fullscreen_element: Some("inner"),
            backdrop_paint_order: &["outer::backdrop", "outer", "inner::backdrop", "inner"],
            matches_fullscreen_pseudo: &["outer", "inner"],
        },
        TopLayerStep {
            action: "re-request outer.requestFullscreen({ navigationUI: 'show' }) promotes outer",
            top_layer_stack: &["inner", "outer"],
            doc_fullscreen_element: Some("outer"),
            backdrop_paint_order: &["inner::backdrop", "inner", "outer::backdrop", "outer"],
            matches_fullscreen_pseudo: &["inner", "outer"],
        },
        TopLayerStep {
            action: "document.exitFullscreen() pops outer and reveals inner",
            top_layer_stack: &["inner"],
            doc_fullscreen_element: Some("inner"),
            backdrop_paint_order: &["inner::backdrop", "inner"],
            matches_fullscreen_pseudo: &["inner"],
        },
    ];

    let retarget_cases: &[ShadowRetargetCase] = &[
        ShadowRetargetCase {
            name: "light DOM element has no retargeting",
            target_path: "document > #video",
            doc_fullscreen_element: Some("#video"),
            outer_shadow_element: None,
            inner_shadow_element: None,
            sibling_shadow_element: None,
        },
        ShadowRetargetCase {
            name: "open shadow root retargets document.fullscreenElement to host",
            target_path: "document > #host1 -> openShadow1 > #panel",
            doc_fullscreen_element: Some("#host1"),
            outer_shadow_element: Some("#panel"),
            inner_shadow_element: None,
            sibling_shadow_element: None,
        },
        ShadowRetargetCase {
            name: "closed shadow root retargets document.fullscreenElement to host",
            target_path: "document > #host1 -> closedShadow1 > #secret",
            doc_fullscreen_element: Some("#host1"),
            outer_shadow_element: Some("#secret"),
            inner_shadow_element: None,
            sibling_shadow_element: None,
        },
        ShadowRetargetCase {
            name: "nested shadow roots retarget at every shadow boundary",
            target_path: "document > #host1 -> shadow1 > #host2 -> shadow2 > #leaf",
            doc_fullscreen_element: Some("#host1"),
            outer_shadow_element: Some("#host2"),
            inner_shadow_element: Some("#leaf"),
            sibling_shadow_element: None,
        },
        ShadowRetargetCase {
            name: "slotted light-DOM element stays visible in document, null inside shadow",
            target_path: "document > #host1 > #slotted-child (assigned to shadow1 slot)",
            doc_fullscreen_element: Some("#slotted-child"),
            outer_shadow_element: None,
            inner_shadow_element: None,
            sibling_shadow_element: None,
        },
    ];

    if let (Some(s), Some(r)) = (stack_steps.first(), retarget_cases.first()) {
        let _ = (
            s.action,
            s.top_layer_stack,
            s.doc_fullscreen_element,
            s.backdrop_paint_order,
            s.matches_fullscreen_pseudo,
            r.name,
            r.target_path,
            r.doc_fullscreen_element,
            r.outer_shadow_element,
            r.inner_shadow_element,
            r.sibling_shadow_element,
        );
        unimplemented!(
            "spec gap: WHATWG Fullscreen §2/§5 top-layer & shadow retargeting ({} stack + {} shadow vectors)",
            stack_steps.len(),
            retarget_cases.len(),
        );
    }
}

/// WHATWG Fullscreen §2 `removing steps` & §3 `Document.exitFullscreen()`:
/// Rejecting `exitFullscreen()` when `fullscreenElement` is null, auto-exiting when a fullscreen
/// element or ancestor is removed or moved, and `fullscreenchange` / `fullscreenerror` event
/// dispatch targets, `bubbles`, `composed`, and `cancelable` flags.
#[test]
#[ignore = "spec gap: WHATWG Fullscreen §2/§3 — Document.exitFullscreen(), removing steps, and fullscreenchange/fullscreenerror event dispatch are not implemented"]
fn whatwg_2_3_exit_fullscreen_removing_steps_and_event_dispatch() {
    // event_flags = (bubbles, composed, cancelable)
    #[derive(Debug)]
    struct ExitAndRemovalCase {
        name: &'static str,
        initial_stack: &'static [&'static str],
        operation: &'static str,
        expected_result: Result<&'static [&'static str], &'static str>,
        event_type: Option<&'static str>,
        event_target: Option<&'static str>,
        event_flags: (bool, bool, bool),
    }

    let cases: &[ExitAndRemovalCase] = &[
        ExitAndRemovalCase {
            name: "exitFullscreen() when fullscreenElement is null rejects with TypeError",
            initial_stack: &[],
            operation: "document.exitFullscreen()",
            expected_result: Err("TypeError"),
            event_type: None,
            event_target: None,
            event_flags: (false, false, false),
        },
        ExitAndRemovalCase {
            name: "exitFullscreen() on single-element stack restores empty stack",
            initial_stack: &["video"],
            operation: "document.exitFullscreen()",
            expected_result: Ok(&[]),
            event_type: Some("fullscreenchange"),
            event_target: Some("video"),
            event_flags: (true, true, false),
        },
        ExitAndRemovalCase {
            name: "exitFullscreen() on 2-layer stack pops only top element",
            initial_stack: &["outer", "inner"],
            operation: "document.exitFullscreen()",
            expected_result: Ok(&["outer"]),
            event_type: Some("fullscreenchange"),
            event_target: Some("inner"),
            event_flags: (true, true, false),
        },
        ExitAndRemovalCase {
            name: "removing fullscreen element auto-exits and targets Document",
            initial_stack: &["video"],
            operation: "video.remove()",
            expected_result: Ok(&[]),
            event_type: Some("fullscreenchange"),
            event_target: Some("document"),
            event_flags: (true, true, false),
        },
        ExitAndRemovalCase {
            name: "removing ancestor of fullscreen descendant auto-exits and targets Document",
            initial_stack: &["container > video"],
            operation: "container.remove()",
            expected_result: Ok(&[]),
            event_type: Some("fullscreenchange"),
            event_target: Some("document"),
            event_flags: (true, true, false),
        },
        ExitAndRemovalCase {
            name: "moving fullscreen element to another parent triggers removing steps",
            initial_stack: &["video"],
            operation: "otherParent.appendChild(video)",
            expected_result: Ok(&[]),
            event_type: Some("fullscreenchange"),
            event_target: Some("document"),
            event_flags: (true, true, false),
        },
        ExitAndRemovalCase {
            name: "removing non-fullscreen sibling preserves fullscreen stack without event",
            initial_stack: &["video"],
            operation: "sibling.remove()",
            expected_result: Ok(&["video"]),
            event_type: None,
            event_target: None,
            event_flags: (false, false, false),
        },
        ExitAndRemovalCase {
            name: "failed requestFullscreen() dispatches bubbling composed fullscreenerror on element",
            initial_stack: &[],
            operation: "video.requestFullscreen() [no activation]",
            expected_result: Err("TypeError"),
            event_type: Some("fullscreenerror"),
            event_target: Some("video"),
            event_flags: (true, true, false),
        },
        ExitAndRemovalCase {
            name: "failed requestFullscreen() on disconnected element targets Document",
            initial_stack: &[],
            operation: "detached.requestFullscreen()",
            expected_result: Err("TypeError"),
            event_type: Some("fullscreenerror"),
            event_target: Some("document"),
            event_flags: (true, true, false),
        },
    ];

    if let Some(c) = cases.first() {
        let _ = (
            c.name,
            c.initial_stack,
            c.operation,
            c.expected_result,
            c.event_type,
            c.event_target,
            c.event_flags,
        );
        unimplemented!(
            "spec gap: WHATWG Fullscreen §2/§3 exitFullscreen & removing steps ({} vectors)",
            cases.len()
        );
    }
}
