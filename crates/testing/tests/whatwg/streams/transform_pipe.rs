//! WHATWG Streams §6–§7 `TransformStream` & `QueuingStrategy` and §4.9 `tee()` /
//! `pipeTo()` / `pipeThrough()` WPT spec-gap vectors.

/// WHATWG Streams §6 `TransformStream` lifecycle, error propagation, and cancellation vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §6 TransformStream error propagation and cancellation"]
fn streams_6_transform_lifecycle_and_error_propagation_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct TransformCase {
        name: &'static str,
        section: &'static str,
        expected: &'static str,
    }

    let cases: &[TransformCase] = &[
        TransformCase {
            name: "1-to-N fan-out enqueues multiple output chunks per input chunk",
            section: "§6.5.4 TransformStreamDefaultController.enqueue",
            expected: "readable yields all enqueued chunks in order",
        },
        TransformCase {
            name: "1-to-0 filter drops input chunk without closing readable",
            section: "§6.5.4 TransformStreamDefaultControllerPerformTransform",
            expected: "writable write resolves; readable stays open",
        },
        TransformCase {
            name: "flush() emits trailing chunks before closing readable",
            section: "§6.4.4 TransformStreamDefaultSinkCloseAlgorithm",
            expected: "trailing chunks delivered prior to readable close",
        },
        TransformCase {
            name: "start() throwing synchronously propagates out of new TransformStream()",
            section: "§6.5.3 SetUpTransformStreamDefaultController",
            expected: "constructor throws synchronously",
        },
        TransformCase {
            name: "start() rejecting asynchronously errors both readable and writable",
            section: "§6.5.3 SetUpTransformStreamDefaultController",
            expected: "readable and writable both transition to errored with same reason",
        },
        TransformCase {
            name: "transform() throwing or rejecting errors both readable and writable",
            section: "§6.5.4 TransformStreamDefaultControllerPerformTransform",
            expected: "writer.write() rejects; readable and writable errored",
        },
        TransformCase {
            name: "flush() throwing or rejecting errors readable and rejects writer.close()",
            section: "§6.4.4 TransformStreamDefaultSinkCloseAlgorithm",
            expected: "writer.close() rejects; readable errored with flush error",
        },
        TransformCase {
            name: "readable.cancel(reason) invokes transformer.cancel(reason) and back-propagates to writable",
            section: "§6.4.4 TransformStreamDefaultSourceCancelAlgorithm",
            expected: "transformer.cancel(reason) called; writable errored with reason",
        },
        TransformCase {
            name: "transformer.cancel() throwing rejects readable.cancel() and errors writable",
            section: "§6.4.4 TransformStreamDefaultSourceCancelAlgorithm",
            expected: "readable.cancel() rejects with cancelErr; writable errored with cancelErr",
        },
        TransformCase {
            name: "writable.abort(reason) invokes transformer.cancel(reason) and errors readable",
            section: "§6.4.4 TransformStreamDefaultSinkAbortAlgorithm",
            expected: "transformer.cancel(reason) called; readable errored with reason",
        },
        TransformCase {
            name: "controller.terminate() closes readable and errors writable with TypeError",
            section: "§6.5.4 TransformStreamDefaultController.terminate",
            expected: "readable closed; writable errored with TypeError",
        },
        TransformCase {
            name: "readable backpressure propagates to writable.ready until readable drains",
            section: "§6.4.3 TransformStreamSetBackpressure",
            expected: "writable.ready pends while readable queue >= HWM, resolves on read",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams TransformStream {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Streams §7 `QueuingStrategy` and custom `size()` validation vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §7 QueuingStrategy and custom size() RangeError validation"]
fn streams_7_queuing_strategy_and_size_validation_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct StrategyCase {
        name: &'static str,
        strategy: &'static str,
        hwm: f64,
        chunk_sizes: &'static [f64],
        expected: &'static str,
    }

    let cases: &[StrategyCase] = &[
        StrategyCase {
            name: "CountQueuingStrategy hwm=2 after 1 chunk -> desiredSize=1",
            strategy: "count",
            hwm: 2.0,
            chunk_sizes: &[1.0],
            expected: "desiredSize == 1.0",
        },
        StrategyCase {
            name: "CountQueuingStrategy hwm=2 after 3 chunks -> desiredSize=-1 (backpressure)",
            strategy: "count",
            hwm: 2.0,
            chunk_sizes: &[1.0, 1.0, 1.0],
            expected: "desiredSize == -1.0",
        },
        StrategyCase {
            name: "ByteLengthQueuingStrategy hwm=8 after 5+5 bytes -> desiredSize=-2",
            strategy: "byte_length",
            hwm: 8.0,
            chunk_sizes: &[5.0, 5.0],
            expected: "desiredSize == -2.0",
        },
        StrategyCase {
            name: "negative highWaterMark throws RangeError",
            strategy: "count",
            hwm: -1.0,
            chunk_sizes: &[],
            expected: "RangeError",
        },
        StrategyCase {
            name: "NaN highWaterMark throws RangeError",
            strategy: "byte_length",
            hwm: f64::NAN,
            chunk_sizes: &[],
            expected: "RangeError",
        },
        StrategyCase {
            name: "+Infinity highWaterMark is valid and never exerts backpressure",
            strategy: "count",
            hwm: f64::INFINITY,
            chunk_sizes: &[1.0, 1.0],
            expected: "desiredSize == +Infinity",
        },
        StrategyCase {
            name: "custom size() returning negative value throws RangeError and errors stream",
            strategy: "custom",
            hwm: 4.0,
            chunk_sizes: &[-1.0],
            expected: "RangeError + stream errored",
        },
        StrategyCase {
            name: "custom size() returning NaN throws RangeError and errors stream",
            strategy: "custom",
            hwm: 4.0,
            chunk_sizes: &[f64::NAN],
            expected: "RangeError + stream errored",
        },
        StrategyCase {
            name: "custom size() returning +Infinity throws RangeError and errors stream",
            strategy: "custom",
            hwm: 4.0,
            chunk_sizes: &[f64::INFINITY],
            expected: "RangeError + stream errored",
        },
        StrategyCase {
            name: "custom size() returning -Infinity throws RangeError and errors stream",
            strategy: "custom",
            hwm: 4.0,
            chunk_sizes: &[f64::NEG_INFINITY],
            expected: "RangeError + stream errored",
        },
        StrategyCase {
            name: "custom size() returning 0 is valid and preserves desiredSize",
            strategy: "custom",
            hwm: 2.0,
            chunk_sizes: &[0.0, 0.0],
            expected: "desiredSize == 2.0",
        },
        StrategyCase {
            name: "custom size() throwing propagates exception and errors stream",
            strategy: "custom_throws",
            hwm: 2.0,
            chunk_sizes: &[],
            expected: "thrown error propagated + stream errored",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams QueuingStrategy {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Streams §4.9.14 `pipeTo()` / `pipeThrough()` full option & `AbortSignal` matrix vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §4.9.14 pipeTo/pipeThrough preventClose/preventAbort/preventCancel/signal matrix"]
fn streams_4_9_pipe_to_and_pipe_through_options_matrix_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct PipeMatrixCase {
        name: &'static str,
        prevent_close: bool,
        prevent_abort: bool,
        prevent_cancel: bool,
        signal_state: &'static str,
        expected: &'static str,
    }

    let cases: &[PipeMatrixCase] = &[
        PipeMatrixCase {
            name: "default pipeTo locks both streams, transfers chunks, closes dest, unlocks both",
            prevent_close: false,
            prevent_abort: false,
            prevent_cancel: false,
            signal_state: "none",
            expected: "dest closed, source/dest unlocked, pipeTo fulfills",
        },
        PipeMatrixCase {
            name: "pipeTo with locked source or locked dest rejects immediately with TypeError",
            prevent_close: false,
            prevent_abort: false,
            prevent_cancel: false,
            signal_state: "none",
            expected: "TypeError rejection",
        },
        PipeMatrixCase {
            name: "source closes with preventClose=true leaves dest writable and unlocked",
            prevent_close: true,
            prevent_abort: false,
            prevent_cancel: false,
            signal_state: "none",
            expected: "dest stays writable & unlocked, pipeTo fulfills",
        },
        PipeMatrixCase {
            name: "source errors with preventAbort=false aborts dest and rejects pipeTo",
            prevent_close: false,
            prevent_abort: false,
            prevent_cancel: false,
            signal_state: "none",
            expected: "dest aborted with sourceErr, pipeTo rejects(sourceErr)",
        },
        PipeMatrixCase {
            name: "source errors with preventAbort=true leaves dest writable and rejects pipeTo",
            prevent_close: false,
            prevent_abort: true,
            prevent_cancel: false,
            signal_state: "none",
            expected: "dest stays writable & unlocked, pipeTo rejects(sourceErr)",
        },
        PipeMatrixCase {
            name: "dest errors with preventCancel=false cancels source and rejects pipeTo",
            prevent_close: false,
            prevent_abort: false,
            prevent_cancel: false,
            signal_state: "none",
            expected: "source canceled with destErr, pipeTo rejects(destErr)",
        },
        PipeMatrixCase {
            name: "dest errors with preventCancel=true leaves source readable and rejects pipeTo",
            prevent_close: false,
            prevent_abort: false,
            prevent_cancel: true,
            signal_state: "none",
            expected: "source stays readable & unlocked, pipeTo rejects(destErr)",
        },
        PipeMatrixCase {
            name: "pre-aborted signal rejects immediately, aborts dest, cancels source",
            prevent_close: false,
            prevent_abort: false,
            prevent_cancel: false,
            signal_state: "already_aborted",
            expected: "no read started; dest aborted, source canceled, rejects(signal.reason)",
        },
        PipeMatrixCase {
            name: "pre-aborted signal with preventAbort=true and preventCancel=true leaves both open",
            prevent_close: false,
            prevent_abort: true,
            prevent_cancel: true,
            signal_state: "already_aborted",
            expected: "neither aborted nor canceled; unlocked; rejects(signal.reason)",
        },
        PipeMatrixCase {
            name: "mid-pipe abort with default options aborts dest, cancels source, rejects with reason",
            prevent_close: false,
            prevent_abort: false,
            prevent_cancel: false,
            signal_state: "aborted_mid_pipe",
            expected: "dest aborted, source canceled, unlocked, rejects(signal.reason)",
        },
        PipeMatrixCase {
            name: "mid-pipe abort with preventAbort=true, preventCancel=false cancels source only",
            prevent_close: false,
            prevent_abort: true,
            prevent_cancel: false,
            signal_state: "aborted_mid_pipe",
            expected: "source canceled, dest stays writable, rejects(signal.reason)",
        },
        PipeMatrixCase {
            name: "mid-pipe abort with preventAbort=false, preventCancel=true aborts dest only",
            prevent_close: false,
            prevent_abort: false,
            prevent_cancel: true,
            signal_state: "aborted_mid_pipe",
            expected: "dest aborted, source stays readable, rejects(signal.reason)",
        },
        PipeMatrixCase {
            name: "mid-pipe abort with preventAbort=true, preventCancel=true leaves both streams open",
            prevent_close: false,
            prevent_abort: true,
            prevent_cancel: true,
            signal_state: "aborted_mid_pipe",
            expected: "neither aborted nor canceled; unlocked; rejects(signal.reason)",
        },
        PipeMatrixCase {
            name: "pipeThrough({ writable, readable }, options) forwards options and returns readable",
            prevent_close: true,
            prevent_abort: true,
            prevent_cancel: true,
            signal_state: "forwarded",
            expected: "returns transform.readable; internal pipe rejection marked handled",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams pipeTo/pipeThrough matrix {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Streams §4.9.10–§4.9.11 `ReadableStreamDefaultTee` staggered backpressure and `ReadableByteStreamTee` vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §4.9.10-§4.9.11 tee() staggered backpressure and ReadableByteStreamTee"]
fn streams_4_9_tee_backpressure_and_byte_stream_tee_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct TeeCase {
        name: &'static str,
        section: &'static str,
        expected: &'static str,
    }

    let cases: &[TeeCase] = &[
        TeeCase {
            name: "tee() locks source stream and yields two independent ReadableStream branches",
            section: "§4.2.4 ReadableStream.tee",
            expected: "source.locked == true; [branch1, branch2] both readable",
        },
        TeeCase {
            name: "consuming branch1 completely does not lose chunks buffered for branch2",
            section: "§4.9.10 ReadableStreamDefaultTee",
            expected: "branch2 receives full identical chunk sequence",
        },
        TeeCase {
            name: "staggered backpressure: fast branch1 + stalled branch2 pulls on branch1 demand",
            section: "§4.9.10 ReadableStreamDefaultTee",
            expected: "branch1 progresses without blocking; branch2 queues chunks without loss",
        },
        TeeCase {
            name: "canceling only branch1 keeps source alive and branch2 readable",
            section: "§4.9.10 ReadableStreamDefaultTee",
            expected: "source.cancel not called; branch2 continues draining",
        },
        TeeCase {
            name: "canceling both branches cancels source with composite [reason1, reason2] array",
            section: "§4.9.10 ReadableStreamDefaultTee",
            expected: "underlyingSource.cancel([reason1, reason2])",
        },
        TeeCase {
            name: "source error propagates identically to both tee() branches",
            section: "§4.9.10 ReadableStreamDefaultTee",
            expected: "both branches error with same reason",
        },
        TeeCase {
            name: "ReadableByteStreamTee yields two byte streams supporting BYOB readers",
            section: "§4.9.11 ReadableByteStreamTee",
            expected: "both branches accept getReader({ mode: 'byob' })",
        },
        TeeCase {
            name: "ReadableByteStreamTee clones ArrayBufferView for branch2 when both active",
            section: "§4.9.11 ReadableByteStreamTee",
            expected: "branch1 and branch2 receive distinct non-aliased ArrayBuffers",
        },
        TeeCase {
            name: "ReadableByteStreamTee stops cloning after one branch cancels",
            section: "§4.9.11 ReadableByteStreamTee",
            expected: "remaining branch receives direct BYOB/default reads without cloning",
        },
        TeeCase {
            name: "ReadableByteStreamTee canceling both branches cancels source with [reason1, reason2]",
            section: "§4.9.11 ReadableByteStreamTee",
            expected: "underlyingByteSource.cancel([reason1, reason2])",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams tee/byte-tee {case:?} [{} vectors]",
            cases.len()
        );
    }
}
