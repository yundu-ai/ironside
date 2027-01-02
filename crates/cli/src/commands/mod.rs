//! Subcommand implementations grouped into `offline`, `live`, and `dev` modules.

pub mod dev;
pub mod hardware;
pub mod live;
pub mod offline;
pub mod scaffold;

pub use live::{apps, kernel, rpc};
pub use offline::{completions, doctor, schema, trace};
