//! WHATWG Streams Living Standard conformance tests.
//!
//! Normative reference: <https://streams.spec.whatwg.org/>
//!
//! - `active`: exercises real shipped Ironside incremental streaming APIs
//!   (`ironside_widget::StreamingMarkdownState` and `ironside_kernel::InMemoryEventStore`).
//! - `readable`: §4 `ReadableStream`, `ReadableStreamDefaultReader`, `ReadableStreamBYOBReader`,
//!   and `ReadableByteStreamController` WPT spec-gap vectors.
//! - `writable`: §5 `WritableStream` and `WritableStreamDefaultWriter` WPT spec-gap vectors.
//! - `transform_pipe`: §6–§7 `TransformStream` & `QueuingStrategy` plus §4.9 `tee()`,
//!   `pipeTo()`, and `pipeThrough()` WPT spec-gap vectors.

mod active;
mod readable;
mod transform_pipe;
mod writable;
