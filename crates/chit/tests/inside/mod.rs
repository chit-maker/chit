//! Tests that reach inside the crate, past its public API: the chits of
//! every feature and mode against their snapshots, features meeting in
//! containers, real-time commands in every kind of data, fetching URLs,
//! and the generated pages. The rest of `tests/` uses only the public API.

mod combinations;
#[cfg(feature = "docs")]
mod docs;
mod features;
mod realtime;
#[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
mod urls;
