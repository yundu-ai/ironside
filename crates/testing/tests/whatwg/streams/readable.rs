//! WHATWG Streams §4 `ReadableStream`, `ReadableStreamDefaultReader`,
//! `ReadableStreamBYOBReader`, and `ReadableByteStreamController` WPT spec-gap vectors.

/// WHATWG Streams §4.2–§4.6 `ReadableStream` lifecycle, locking, and `releaseLock()` vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §4.2-§4.6 ReadableStream lifecycle and releaseLock semantics"]
fn streams_4_readable_lifecycle_locking_and_release_lock_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct ReadableLifecycleCase {
        name: &'static str,
        section: &'static str,
        expected: &'static str,
    }

    let cases: &[ReadableLifecycleCase] = &[
        ReadableLifecycleCase {
            name: "initial state is readable and unlocked",
            section: "§4.2.3 ReadableStream constructor",
            expected: "locked == false, state == readable",
        },
        ReadableLifecycleCase {
            name: "getReader() locks stream; second getReader() throws TypeError",
            section: "§4.2.4 getReader / §2.6 locking",
            expected: "TypeError on second lock acquisition",
        },
        ReadableLifecycleCase {
            name: "controller.close() transitions readable -> closed with desiredSize == 0",
            section: "§4.6.4 ReadableStreamDefaultController.close",
            expected: "state == closed, desiredSize == 0",
        },
        ReadableLifecycleCase {
            name: "enqueue() after close() throws TypeError",
            section: "§4.6.4 ReadableStreamDefaultController.enqueue",
            expected: "TypeError",
        },
        ReadableLifecycleCase {
            name: "controller.error(reason) resets queue, desiredSize == null, read() rejects",
            section: "§4.6.4 ReadableStreamDefaultController.error",
            expected: "queue cleared, desiredSize == null, read rejects with reason",
        },
        ReadableLifecycleCase {
            name: "releaseLock() with pending read() rejects all pending reads with TypeError",
            section: "§4.4.4 ReadableStreamReaderGenericRelease",
            expected: "every pending read promise rejects with TypeError",
        },
        ReadableLifecycleCase {
            name: "releaseLock() rejects unsettled reader.closed with TypeError",
            section: "§4.4.4 ReadableStreamReaderGenericRelease",
            expected: "reader.closed rejects with TypeError; stream remains readable",
        },
        ReadableLifecycleCase {
            name: "releaseLock() after stream closed replaces reader.closed with TypeError rejection",
            section: "§4.4.4 ReadableStreamReaderGenericRelease",
            expected: "new reader.closed promise rejected with TypeError",
        },
        ReadableLifecycleCase {
            name: "subsequent reader.read() after releaseLock() rejects with TypeError",
            section: "§4.4.4 ReadableStreamDefaultReader.read",
            expected: "TypeError rejection without touching stream",
        },
        ReadableLifecycleCase {
            name: "re-acquiring reader after releaseLock() drains remaining queued chunks",
            section: "§4.2.4 getReader",
            expected: "new reader observes unread FIFO chunks",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams readable lifecycle {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Streams §4.6 `start`/`pull`/`cancel` asynchronous re-entrancy and ordering vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §4.6 start/pull/cancel async reentrancy and ordering"]
fn streams_4_readable_start_pull_cancel_reentrancy_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct ReentrancyCase {
        name: &'static str,
        section: &'static str,
        expected_order: &'static str,
    }

    let cases: &[ReentrancyCase] = &[
        ReentrancyCase {
            name: "start() executes synchronously before constructor returns",
            section: "§4.6.3 SetUpReadableStreamDefaultController",
            expected_order: "start -> constructor_return -> pull",
        },
        ReentrancyCase {
            name: "pull() waits until start() promise fulfills before first invocation",
            section: "§4.6.4 ReadableStreamDefaultControllerCallPullIfNeeded",
            expected_order: "start_pending -> start_fulfill -> pull_1",
        },
        ReentrancyCase {
            name: "synchronous enqueue() inside start() meeting HWM suppresses initial pull()",
            section: "§4.6.4 ReadableStreamDefaultControllerShouldCallPull",
            expected_order: "start(enqueue) -> no_pull_until_read",
        },
        ReentrancyCase {
            name: "pullAgain flag re-invokes pull() after resolution if desiredSize > 0",
            section: "§4.6.4 ReadableStreamDefaultControllerCallPullIfNeeded",
            expected_order: "pull_1 -> read_during_pull_1 -> pull_1_resolve -> pull_2",
        },
        ReentrancyCase {
            name: "re-entrant enqueue() inside pull() does not cause nested pull() invocation",
            section: "§4.6.4 ReadableStreamDefaultControllerCallPullIfNeeded",
            expected_order: "pull_1(enqueue) -> pull_1_return -> pull_2_if_needed",
        },
        ReentrancyCase {
            name: "cancel(reason) during pending start() invokes underlyingSource.cancel(reason)",
            section: "§4.2.4 ReadableStreamCancel / §4.6.4 CancelSteps",
            expected_order: "start_pending -> cancel_called -> reader_closed_fulfilled",
        },
        ReentrancyCase {
            name: "cancel(reason) while pull() is in-flight does not wait for pull() promise",
            section: "§4.6.4 ReadableStreamDefaultController.CancelSteps",
            expected_order: "pull_pending -> cancel_immediate -> queue_reset",
        },
        ReentrancyCase {
            name: "stream.cancel() on locked stream rejects with TypeError",
            section: "§4.2.4 ReadableStream.cancel",
            expected_order: "locked -> TypeError rejection",
        },
        ReentrancyCase {
            name: "reader.cancel(reason) resolves pending read() with done=true and fulfills closed",
            section: "§4.4.4 ReadableStreamReaderGenericCancel",
            expected_order: "pending_read({undefined,true}) -> closed_fulfilled",
        },
        ReentrancyCase {
            name: "synchronous throw in start() propagates out of new ReadableStream()",
            section: "§4.6.3 SetUpReadableStreamDefaultController",
            expected_order: "constructor throws synchronously",
        },
        ReentrancyCase {
            name: "async rejection of start() errors stream and rejects pending read/closed",
            section: "§4.6.3 SetUpReadableStreamDefaultController",
            expected_order: "start_reject -> stream_errored -> read_and_closed_reject",
        },
        ReentrancyCase {
            name: "pull() rejection transitions stream to errored and clears queue",
            section: "§4.6.4 ReadableStreamDefaultControllerCallPullIfNeeded",
            expected_order: "pull_reject -> stream_errored -> desiredSize_null",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams start/pull/cancel reentrancy {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Streams §4.5 & §4.7–§4.8 BYOB `respond()`, `respondWithNewView()`, and `autoAllocateChunkSize` vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §4.5/§4.7-§4.8 BYOB respond/respondWithNewView/autoAllocateChunkSize"]
fn streams_4_readable_byob_respond_and_auto_allocate_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct ByobCase {
        name: &'static str,
        section: &'static str,
        expected: &'static str,
    }

    let cases: &[ByobCase] = &[
        ByobCase {
            name: "ReadableStream({ type: 'bytes' }) supports getReader({ mode: 'byob' })",
            section: "§4.5 ReadableStreamBYOBReader",
            expected: "returns ReadableStreamBYOBReader locked to byte stream",
        },
        ByobCase {
            name: "getReader({ mode: 'byob' }) on default non-byte stream throws TypeError",
            section: "§4.2.4 ReadableStream.getReader",
            expected: "TypeError",
        },
        ByobCase {
            name: "byobRequest.respond(n) transfers buffer and resolves read() with n-byte view",
            section: "§4.8.4 ReadableStreamBYOBRequest.respond",
            expected: "done=false, value.byteLength == n, caller buffer detached",
        },
        ByobCase {
            name: "byobRequest.respond(0) on open stream throws RangeError",
            section: "§4.7.4 ReadableByteStreamControllerRespond",
            expected: "RangeError",
        },
        ByobCase {
            name: "byobRequest.respond(0) after controller.close() resolves done=true empty view",
            section: "§4.7.4 ReadableByteStreamControllerRespond",
            expected: "done=true, value.byteLength == 0",
        },
        ByobCase {
            name: "byobRequest.respond(n > view.byteLength) throws RangeError",
            section: "§4.7.4 ReadableByteStreamControllerRespond",
            expected: "RangeError",
        },
        ByobCase {
            name: "byobRequest.respondWithNewView(view) transfers replacement buffer to reader",
            section: "§4.8.4 ReadableStreamBYOBRequest.respondWithNewView",
            expected: "resolves read() with replacement view; original buffer remains usable",
        },
        ByobCase {
            name: "respondWithNewView() with mismatched byteOffset or oversized byteLength throws RangeError",
            section: "§4.7.4 ReadableByteStreamControllerRespondWithNewView",
            expected: "RangeError",
        },
        ByobCase {
            name: "autoAllocateChunkSize allocates exact ArrayBuffer when default reader pulls",
            section: "§4.7.3 SetUpReadableByteStreamController",
            expected: "controller.byobRequest.view.byteLength == autoAllocateChunkSize",
        },
        ByobCase {
            name: "autoAllocateChunkSize == 0 or negative throws TypeError/RangeError in constructor",
            section: "§4.7.3 SetUpReadableByteStreamControllerFromUnderlyingSource",
            expected: "RangeError / TypeError",
        },
        ByobCase {
            name: "controller.enqueue(view) on byte stream satisfies pending BYOB read",
            section: "§4.7.4 ReadableByteStreamControllerEnqueue",
            expected: "copies/transfers bytes into pending pull-into descriptor",
        },
        ByobCase {
            name: "byobReader.read(view, { min }) accumulates responds until >= min elements",
            section: "§4.5.4 ReadableStreamBYOBReader.read",
            expected: "holds promise until bytesFilled >= min * elementSize",
        },
        ByobCase {
            name: "byobReader.read(view, { min: 0 }) rejects with TypeError; min > length rejects RangeError",
            section: "§4.5.4 ReadableStreamBYOBReader.read",
            expected: "TypeError for min==0; RangeError for min > view.length",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams BYOB respond/autoAllocate {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Streams §4.5 & §4.7–§4.8 zero-length view rejection, detached `ArrayBuffer`, and alignment vectors.
#[test]
#[ignore = "spec gap: WHATWG Streams §4.5/§4.7-§4.8 zero-length view and detached ArrayBuffer handling"]
fn streams_4_readable_byob_zero_length_and_detached_buffer_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct ByobEdgeCase {
        name: &'static str,
        section: &'static str,
        expected_error: &'static str,
    }

    let cases: &[ByobEdgeCase] = &[
        ByobEdgeCase {
            name: "byobReader.read(zeroLengthUint8Array) rejects with TypeError without detaching",
            section: "§4.5.4 ReadableStreamBYOBReader.read",
            expected_error: "TypeError (buffer stays attached)",
        },
        ByobEdgeCase {
            name: "byobReader.read(detachedView) rejects with TypeError",
            section: "§4.5.4 ReadableStreamBYOBReader.read",
            expected_error: "TypeError",
        },
        ByobEdgeCase {
            name: "byobReader.read(validView) detaches input ArrayBuffer synchronously on call",
            section: "§4.7.4 ReadableByteStreamControllerPullInto",
            expected_error: "none (input.buffer.byteLength becomes 0 immediately)",
        },
        ByobEdgeCase {
            name: "controller.enqueue(zeroLengthView) on byte stream throws TypeError",
            section: "§4.7.4 ReadableByteStreamController.enqueue",
            expected_error: "TypeError",
        },
        ByobEdgeCase {
            name: "controller.enqueue(detachedView) on byte stream throws TypeError",
            section: "§4.7.4 ReadableByteStreamController.enqueue",
            expected_error: "TypeError",
        },
        ByobEdgeCase {
            name: "byobRequest.respondWithNewView(detachedView) throws TypeError",
            section: "§4.8.4 ReadableStreamBYOBRequest.respondWithNewView",
            expected_error: "TypeError",
        },
        ByobEdgeCase {
            name: "byobRequest.respondWithNewView(zeroLengthView) on open stream throws RangeError",
            section: "§4.8.4 ReadableStreamBYOBRequest.respondWithNewView",
            expected_error: "RangeError",
        },
        ByobEdgeCase {
            name: "second byobRequest.respond() on already-invalidated request throws TypeError",
            section: "§4.8.4 ReadableStreamBYOBRequest.respond",
            expected_error: "TypeError",
        },
        ByobEdgeCase {
            name: "byobReader.releaseLock() with pending BYOB read rejects read with TypeError",
            section: "§4.5.4 ReadableStreamBYOBReader.releaseLock",
            expected_error: "TypeError + invalidates active byobRequest",
        },
        ByobEdgeCase {
            name: "Uint16Array/Uint32Array BYOB read with unaligned partial respond handles element remainder",
            section: "§4.7.4 ReadableByteStreamControllerCommitPullIntoDescriptor",
            expected_error: "defers partial element or throws RangeError on misaligned close",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Streams BYOB zero-length/detached {case:?} [{} vectors]",
            cases.len()
        );
    }
}
