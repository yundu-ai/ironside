//! Zero-residue instrumentation macros (ADR-0019 §2).
//!
//! `debug_event!`, `debug_span!`, `debug_counter!`, and `debug_span_record!` expand ONLY when
//! both `feature = "debug"` and `debug_assertions` are active. Otherwise they expand to no-ops
//! without evaluating any argument expressions.

/// Records a [`crate::DebugEvent`] into the thread-local ring buffer when both
/// `feature = "debug"` and `debug_assertions` are enabled.
///
/// Supports 4-argument, 5-argument (with `duration_us`), and structured named-field forms:
/// - `debug_event!(layer, kind, target, detail)`
/// - `debug_event!(layer, kind, target, detail, duration_us)`
/// - `debug_event!(layer, kind, target, detail; "key" => value, ...)`
/// - `debug_event!(layer, kind, target, detail, duration_us; "key" => value, ...)`
///
/// When disabled (including all release builds even if `feature = "debug"` is enabled),
/// this macro expands to `()` and guarantees none of its arguments are evaluated.
#[cfg(all(feature = "debug", debug_assertions))]
#[macro_export]
macro_rules! debug_event {
    ($layer:expr, $kind:expr, $target:expr, $detail:expr $(,)?) => {{
        #[cfg(debug_assertions)]
        {
            let __ironside_layer: $crate::DebugLayer = $layer;
            if $crate::is_layer_enabled(__ironside_layer) {
                $crate::push_event(
                    __ironside_layer,
                    $kind,
                    $target,
                    $detail,
                    ::core::option::Option::None,
                );
            }
        }
    }};
    ($layer:expr, $kind:expr, $target:expr, $detail:expr, $duration_us:expr $(,)?) => {{
        #[cfg(debug_assertions)]
        {
            let __ironside_layer: $crate::DebugLayer = $layer;
            if $crate::is_layer_enabled(__ironside_layer) {
                $crate::push_event(
                    __ironside_layer,
                    $kind,
                    $target,
                    $detail,
                    ::core::option::Option::Some($duration_us),
                );
            }
        }
    }};
    ($layer:expr, $kind:expr, $target:expr, $detail:expr; $($k:expr => $v:expr),+ $(,)?) => {{
        #[cfg(debug_assertions)]
        {
            let __ironside_layer: $crate::DebugLayer = $layer;
            if $crate::is_layer_enabled(__ironside_layer) {
                $crate::push_event_with_fields(
                    __ironside_layer,
                    $kind,
                    $target,
                    $detail,
                    ::core::option::Option::None,
                    ::std::vec![$(
                        (
                            ::core::convert::Into::<::std::string::String>::into($k),
                            ::core::convert::Into::<$crate::DebugValue>::into($v),
                        )
                    ),+],
                );
            }
        }
    }};
    (
        $layer:expr,
        $kind:expr,
        $target:expr,
        $detail:expr,
        $duration_us:expr;
        $($k:expr => $v:expr),+ $(,)?
    ) => {{
        #[cfg(debug_assertions)]
        {
            let __ironside_layer: $crate::DebugLayer = $layer;
            if $crate::is_layer_enabled(__ironside_layer) {
                $crate::push_event_with_fields(
                    __ironside_layer,
                    $kind,
                    $target,
                    $detail,
                    ::core::option::Option::Some($duration_us),
                    ::std::vec![$(
                        (
                            ::core::convert::Into::<::std::string::String>::into($k),
                            ::core::convert::Into::<$crate::DebugValue>::into($v),
                        )
                    ),+],
                );
            }
        }
    }};
}

/// Records a [`crate::DebugEvent`] when Debug Mode is enabled; expands to `()` without
/// evaluating any arguments when disabled.
#[cfg(not(all(feature = "debug", debug_assertions)))]
#[macro_export]
macro_rules! debug_event {
    ($layer:expr, $kind:expr, $target:expr, $detail:expr $(,)?) => {
        ()
    };
    ($layer:expr, $kind:expr, $target:expr, $detail:expr, $duration_us:expr $(,)?) => {
        ()
    };
    ($layer:expr, $kind:expr, $target:expr, $detail:expr; $($k:expr => $v:expr),+ $(,)?) => {
        ()
    };
    (
        $layer:expr,
        $kind:expr,
        $target:expr,
        $detail:expr,
        $duration_us:expr;
        $($k:expr => $v:expr),+ $(,)?
    ) => {
        ()
    };
}

/// Enters a timed RAII span returning `Option<DebugSpanGuard>` when both `feature = "debug"`
/// and `debug_assertions` are active.
///
/// Expands to `None::<()>` without evaluating any arguments when disabled.
#[cfg(all(feature = "debug", debug_assertions))]
#[macro_export]
macro_rules! debug_span {
    ($layer:expr, $kind:expr, $target:expr, $detail:expr $(,)?) => {{
        let __ironside_layer: $crate::DebugLayer = $layer;
        if $crate::is_layer_enabled(__ironside_layer) {
            $crate::enter_span(
                __ironside_layer,
                $kind,
                $target,
                $detail,
                ::std::vec::Vec::new(),
            )
        } else {
            ::core::option::Option::None
        }
    }};
    ($layer:expr, $kind:expr, $target:expr, $detail:expr; $($k:expr => $v:expr),+ $(,)?) => {{
        let __ironside_layer: $crate::DebugLayer = $layer;
        if $crate::is_layer_enabled(__ironside_layer) {
            $crate::enter_span(
                __ironside_layer,
                $kind,
                $target,
                $detail,
                ::std::vec![$(
                    (
                        ::core::convert::Into::<::std::string::String>::into($k),
                        ::core::convert::Into::<$crate::DebugValue>::into($v),
                    )
                ),+],
            )
        } else {
            ::core::option::Option::None
        }
    }};
}

/// Enters a timed RAII span when Debug Mode is enabled; expands to `None::<()>` without
/// evaluating any arguments when disabled.
#[cfg(not(all(feature = "debug", debug_assertions)))]
#[macro_export]
macro_rules! debug_span {
    ($layer:expr, $kind:expr, $target:expr, $detail:expr $(,)?) => {
        ::core::option::Option::<()>::None
    };
    ($layer:expr, $kind:expr, $target:expr, $detail:expr; $($k:expr => $v:expr),+ $(,)?) => {
        ::core::option::Option::<()>::None
    };
}

/// Updates or appends typed fields on an active `Option<DebugSpanGuard>` returned by
/// [`debug_span!`]. Expands to `()` without evaluating any arguments when disabled.
#[cfg(all(feature = "debug", debug_assertions))]
#[macro_export]
macro_rules! debug_span_record {
    ($span:expr; $($k:expr => $v:expr),+ $(,)?) => {{
        #[cfg(debug_assertions)]
        if let ::core::option::Option::Some(__ironside_span) = &$span {
            $(
                __ironside_span.record_field($k, $v);
            )+
        }
    }};
}

/// Updates or appends typed fields on an active span when Debug Mode is enabled; expands to `()`
/// without evaluating any arguments when disabled.
#[cfg(not(all(feature = "debug", debug_assertions)))]
#[macro_export]
macro_rules! debug_span_record {
    ($span:expr; $($k:expr => $v:expr),+ $(,)?) => {
        ()
    };
}

/// Records a numeric counter event (`DebugEventKind::Counter`) when both `feature = "debug"`
/// and `debug_assertions` are enabled. Expands to `()` without evaluating any arguments otherwise.
#[cfg(all(feature = "debug", debug_assertions))]
#[macro_export]
macro_rules! debug_counter {
    ($layer:expr, $name:expr, $value:expr $(,)?) => {{
        #[cfg(debug_assertions)]
        {
            let __ironside_layer: $crate::DebugLayer = $layer;
            if $crate::is_layer_enabled(__ironside_layer) {
                $crate::push_counter(__ironside_layer, $name, $value);
            }
        }
    }};
}

/// Records a numeric counter event when Debug Mode is enabled; expands to `()` without
/// evaluating any arguments when disabled.
#[cfg(not(all(feature = "debug", debug_assertions)))]
#[macro_export]
macro_rules! debug_counter {
    ($layer:expr, $name:expr, $value:expr $(,)?) => {
        ()
    };
}
