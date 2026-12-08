//! Infrastructure shared by every integration-test crate (`api`, `admin`, future `user`).
//! Nothing role- or endpoint-specific lives here; a helper moves here only once
//! two or more test crates need it.
//!
//! Each test crate compiles this module separately and uses a different subset,
//! so "unused" here is expected. Scoped to `tests/common` only; never in `src/`.
#![allow(dead_code, unused_imports)]
mod db_setup;
pub(crate) mod helpers;
pub(crate) mod html;
mod session;
mod startup;
mod telemetry;
pub(crate) mod users;
pub(crate) mod worker;

pub(crate) use session::TestSession;
pub(crate) use startup::TestApp;
