//! WHATWG Streams §5 `WritableStream` and `WritableStreamDefaultWriter` WPT spec-gap vectors.

/// WHATWG Streams §5.2–§5.5 `WritableStream` lifecycle, locking, and FIFO write vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §5.2-§5.5 WritableStream lifecycle and FIFO write semantics"]
fn streams_5_writable_lifecycle_locking_and_fifo_write_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct WritableLifecycleCase {
        name: &'static str,
        section: &'static str,
        expected: &'static str,
    }

    let cases: &[WritableLifecycleCase] = &[
        WritableLifecycleCase {
            name: "initial state is writable and unlocked; getWriter() acquires exclusive lock",
            section: "§5.2.4 WritableStream.getWriter",
            expected: "locked transitions false -> true",
        },
        WritableLifecycleCase {
            name: "second getWriter() on locked WritableStream throws TypeError",
            section: "§5.2.4 WritableStream.getWriter",
            expected: "TypeError",
        },
        WritableLifecycleCase {
            name: "writer.write(chunk) serializes writes strictly in FIFO order to sink.write",
            section: "§5.4.4 WritableStreamDefaultWriter.write",
            expected: "sink.write receives chunks strictly in submission order",
        },
        WritableLifecycleCase {
            name: "writer.close() drains all queued chunks before invoking underlyingSink.close",
            section: "§5.4.4 WritableStreamDefaultWriter.close",
            expected: "all prior sink.write calls settle before sink.close",
        },
        WritableLifecycleCase {
            name: "writer.write() after writer.close() rejects with TypeError",
            section: "§5.4.4 WritableStreamDefaultWriter.write",
            expected: "TypeError rejection",
        },
        WritableLifecycleCase {
            name: "second writer.close() call rejects with TypeError",
            section: "§5.4.4 WritableStreamDefaultWriter.close",
            expected: "TypeError rejection",
        },
        WritableLifecycleCase {
            name: "writer.releaseLock() unlocks stream while in-flight writes continue settling",
            section: "§5.4.4 WritableStreamDefaultWriter.releaseLock",
            expected: "locked == false; prior write promises still resolve",
        },
        WritableLifecycleCase {
            name: "writer.write() on released writer rejects with TypeError",
            section: "§5.4.4 WritableStreamDefaultWriter.write",
            expected: "TypeError rejection",
        },
        WritableLifecycleCase {
            name: "controller.error(e) transitions writable -> errored with desiredSize == null",
            section: "§5.5.4 WritableStreamDefaultController.error",
            expected: "state == errored, desiredSize == null, closed rejects with e",
        },
        WritableLifecycleCase {
            name: "sink.write() rejection transitions stream to errored and rejects queued writes",
            section: "§5.3.12 WritableStreamFinishInFlightWriteWithError",
            expected: "current and queued write promises reject with sink error",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams writable lifecycle {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Streams §5.2–§5.5 `write`/`close`/`abort` race conditions, `start` wait, and priority vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §5.2-§5.5 write/close/abort races and start-wait semantics"]
fn streams_5_writable_write_close_abort_race_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct WritableRaceCase {
        name: &'static str,
        section: &'static str,
        expected: &'static str,
    }

    let cases: &[WritableRaceCase] = &[
        WritableRaceCase {
            name: "abort(reason) while start() is pending waits for start() before calling sink.abort()",
            section: "§5.3.7 WritableStreamStartErroring / FinishErroring",
            expected: "start_fulfill -> sink.abort(reason) -> abort_fulfill",
        },
        WritableRaceCase {
            name: "abort(reason) while start() rejects skips sink.abort() and errors stream with start error",
            section: "§5.5.3 SetUpWritableStreamDefaultController",
            expected: "sink.abort not called; abort() rejects or settles per erroring state",
        },
        WritableRaceCase {
            name: "abort(reason) while write() is in-flight waits for active write, drops queued writes",
            section: "§5.3.8 WritableStreamFinishErroring",
            expected: "in-flight write settles -> queued writes reject(reason) -> sink.abort(reason)",
        },
        WritableRaceCase {
            name: "abort(reason) takes priority over queued closeRequest behind pending writes",
            section: "§5.3.7 WritableStreamAbort",
            expected: "close() rejects with reason; sink.close() never called; sink.abort(reason) called",
        },
        WritableRaceCase {
            name: "abort(reason) while sink.close() is already in-flight waits for sink.close()",
            section: "§5.3.7 WritableStreamAbort",
            expected: "if sink.close() fulfills -> abort() fulfills without calling sink.abort()",
        },
        WritableRaceCase {
            name: "abort(reason) when in-flight sink.close() rejects rejects abort() with close error",
            section: "§5.3.14 WritableStreamFinishInFlightCloseWithError",
            expected: "sink.abort() not called; abort() and closed reject with close error",
        },
        WritableRaceCase {
            name: "abort(reason) on already closed stream fulfills undefined without calling sink.abort()",
            section: "§5.3.7 WritableStreamAbort",
            expected: "fulfills undefined; sink.abort not invoked",
        },
        WritableRaceCase {
            name: "abort(reason) on already errored stream rejects with storedError without calling sink.abort()",
            section: "§5.3.7 WritableStreamAbort",
            expected: "rejects with storedError; sink.abort not invoked",
        },
        WritableRaceCase {
            name: "sink.abort() rejection rejects writer.abort() while writer.closed rejects with original reason",
            section: "§5.3.8 WritableStreamFinishErroring",
            expected: "abort() rejects with sinkAbortErr; closed rejects with abortReason",
        },
        WritableRaceCase {
            name: "controller.signal aborts synchronously when stream.abort(reason) is called",
            section: "§5.3.7 WritableStreamAbort / §5.5.4 signal",
            expected: "controller.signal.aborted == true, reason == abortReason",
        },
        WritableRaceCase {
            name: "controller.signal aborts synchronously when controller.error(e) is called",
            section: "§5.5.4 WritableStreamDefaultController.error",
            expected: "controller.signal.aborted == true, reason == e",
        },
        WritableRaceCase {
            name: "write() submitted after abort() begins rejects immediately without entering sink.write()",
            section: "§5.4.4 WritableStreamDefaultWriterWrite",
            expected: "write rejects with storedError; sink.write never called",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams writable race {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Streams §5.4–§5.5 backpressure `desiredSize` and `ready` Promise replacement timing vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §5.4-§5.5 backpressure desiredSize and ready Promise replacement"]
fn streams_5_writable_backpressure_desired_size_and_ready_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct BackpressureCase {
        name: &'static str,
        section: &'static str,
        expected: &'static str,
    }

    let cases: &[BackpressureCase] = &[
        BackpressureCase {
            name: "desiredSize > 0 at construction -> writer.ready is immediately fulfilled",
            section: "§5.4.3 SetUpWritableStreamDefaultWriter",
            expected: "ready resolves immediately with undefined",
        },
        BackpressureCase {
            name: "highWaterMark == 0 -> initial desiredSize == 0 and writer.ready starts pending",
            section: "§5.3.16 WritableStreamUpdateBackpressure",
            expected: "desiredSize == 0, backpressure == true, ready pending",
        },
        BackpressureCase {
            name: "desiredSize dropping from > 0 to <= 0 replaces writer.ready with fresh pending Promise",
            section: "§5.4.4 WritableStreamDefaultWriterResetReadyPromise",
            expected: "oldReady !== newReady; newReady is pending",
        },
        BackpressureCase {
            name: "desiredSize rising from <= 0 to > 0 fulfills existing pending writer.ready Promise",
            section: "§5.3.16 WritableStreamUpdateBackpressure",
            expected: "same Promise identity resolves to undefined",
        },
        BackpressureCase {
            name: "writes keeping desiredSize > 0 preserve existing fulfilled writer.ready identity",
            section: "§5.3.16 WritableStreamUpdateBackpressure",
            expected: "oldReady === newReady (already fulfilled)",
        },
        BackpressureCase {
            name: "entering erroring while writer.ready is pending rejects that exact ready Promise",
            section: "§5.3.7 WritableStreamStartErroring",
            expected: "same Promise rejects with storedError",
        },
        BackpressureCase {
            name: "entering erroring while writer.ready is fulfilled replaces ready with rejected Promise",
            section: "§5.3.7 WritableStreamStartErroring",
            expected: "oldReady !== newReady; newReady rejects with storedError",
        },
        BackpressureCase {
            name: "writer.releaseLock() rejects pending ready or replaces fulfilled ready with TypeError",
            section: "§5.4.4 WritableStreamDefaultWriterRelease",
            expected: "writer.ready rejects with TypeError",
        },
        BackpressureCase {
            name: "desiredSize returns 0 in erroring and closed states, and null in errored state",
            section: "§5.5.4 WritableStreamDefaultControllerGetDesiredSize",
            expected: "erroring -> 0, closed -> 0, errored -> null",
        },
        BackpressureCase {
            name: "writes queued while start() is pending immediately reduce desiredSize and trigger backpressure",
            section: "§5.5.4 WritableStreamDefaultControllerWrite",
            expected: "desiredSize decrements before start() settles; ready turns pending at <= 0",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams writable backpressure {case:?} [{} vectors]",
            cases.len()
        );
    }
}
