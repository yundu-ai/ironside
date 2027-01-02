//! Active conformance tests against shipped Ironside production route pattern APIs.

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_widget::controls::navigation::router::{
    LazyRoute, LazyRouteRegistry, PatternSegment, RouteEntry, RoutePattern, normalize_path,
};

struct StubRouteComponent;

impl Component for StubRouteComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(Vec::new())
    }
}

#[test]
fn urlpattern_active_route_pattern_matching_and_decoding() {
    struct MatchCase {
        pattern: &'static str,
        path: &'static str,
        expected: Option<&'static [(&'static str, &'static str)]>,
    }

    const CASES: &[MatchCase] = &[
        MatchCase {
            pattern: "/",
            path: "/",
            expected: Some(&[]),
        },
        MatchCase {
            pattern: "/",
            path: "///",
            expected: Some(&[]),
        },
        MatchCase {
            pattern: "/users/:id",
            path: "/users/42",
            expected: Some(&[("id", "42")]),
        },
        MatchCase {
            pattern: "/users/:id",
            path: "/users/42/extra",
            expected: None,
        },
        MatchCase {
            pattern: "/orgs/:org/repos/:repo",
            path: "/orgs/ironside/repos/core/",
            expected: Some(&[("org", "ironside"), ("repo", "core")]),
        },
        MatchCase {
            pattern: "/files/*",
            path: "/files/a/b/c.pdf",
            expected: Some(&[("*", "a/b/c.pdf")]),
        },
        MatchCase {
            pattern: "/files/*",
            path: "/files",
            expected: Some(&[("*", "")]),
        },
        MatchCase {
            pattern: "/a/*/b",
            path: "/a/mid/b",
            expected: Some(&[("*", "mid")]),
        },
        MatchCase {
            pattern: "/a/*/b",
            path: "/a/m1/m2/b",
            expected: None,
        },
        MatchCase {
            pattern: "/docs/:slug",
            path: "/docs/hello%20%E4%B8%96%E7%95%8C",
            expected: Some(&[("slug", "hello 世界")]),
        },
        MatchCase {
            pattern: "/hello world/item",
            path: "/hello%20world/item",
            expected: Some(&[]),
        },
        MatchCase {
            pattern: "/users/:id",
            path: "/posts/42",
            expected: None,
        },
    ];

    for case in CASES {
        let compiled = RoutePattern::new(case.pattern);
        let matched = compiled.matches(case.path);
        match (matched, case.expected) {
            (Some(m), Some(expected_params)) => {
                assert_eq!(
                    m.params.len(),
                    expected_params.len(),
                    "pattern={} path={}",
                    case.pattern,
                    case.path
                );
                for &(k, v) in expected_params {
                    assert_eq!(
                        m.params.get(k).map(String::as_str),
                        Some(v),
                        "pattern={} path={} key={k}",
                        case.pattern,
                        case.path
                    );
                }
            }
            (None, None) => {}
            (got, exp) => panic!(
                "pattern={} path={}: got {got:?}, expected {exp:?}",
                case.pattern, case.path
            ),
        }
    }

    // Verify path normalization and parsed segment kinds.
    assert_eq!(normalize_path(""), "/");
    assert_eq!(normalize_path("users//42/"), "/users/42");
    let compiled = RoutePattern::new("/users/:id/*");
    assert_eq!(
        compiled.segments(),
        &[
            PatternSegment::Static("users".into()),
            PatternSegment::Param("id".into()),
            PatternSegment::Wildcard,
        ]
    );
}

#[test]
fn urlpattern_active_specificity_and_lazy_registry_resolution() {
    // Specificity ordering: Static > Param > Wildcard; non-wildcard always beats wildcard.
    let p_static = RoutePattern::new("/users/new");
    let p_param = RoutePattern::new("/users/:id");
    let p_prefix_wc = RoutePattern::new("/users/*");
    let p_root_wc = RoutePattern::new("/*");
    assert!(p_static.specificity() > p_param.specificity());
    assert!(p_param.specificity() > p_prefix_wc.specificity());
    assert!(p_prefix_wc.specificity() > p_root_wc.specificity());

    // Register intentionally in reverse specificity order; LazyRouteRegistry must still pick best.
    let registry = LazyRouteRegistry::new()
        .register(LazyRoute::new("/*", |_, _, _| StubRouteComponent))
        .register(LazyRoute::new("/users/*", |_, _, _| StubRouteComponent))
        .register(LazyRoute::new("/users/:id", |_, _, _| StubRouteComponent))
        .register(LazyRoute::new("/users/new", |_, _, _| StubRouteComponent));

    const RESOLUTION_CASES: &[(&str, &str)] = &[
        ("/users/new", "/users/new"),
        ("/users/99", "/users/:id"),
        ("/users/99/settings", "/users/*"),
        ("/other/page", "/*"),
    ];
    for &(path, expected_route) in RESOLUTION_CASES {
        let (route, matched) = registry
            .match_path(path)
            .unwrap_or_else(|| panic!("expected match for {path}"));
        assert_eq!(route.path, expected_route, "path={path}");

        // merge_into_entry preserves explicit params already on RouteEntry.
        let entry = RouteEntry::new(path, "Title").with_param("id", "override");
        let merged = matched.merge_into_entry(&entry);
        assert_eq!(
            merged.params.get("id").map(String::as_str),
            Some("override")
        );
    }
}
