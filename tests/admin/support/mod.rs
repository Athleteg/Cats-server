//! Helpers shared by files of the `admin` test crate only.
//! - `flow`: /admin routes (one fn = one request, no assertions)
//! - `announcements`: multi-step announcement fixtures
//! - `db`: assertions on admin-owned tables
//! - `delivery_worker`: adapter over `common::worker`
pub(crate) mod announcements;
mod app;
pub(crate) mod db;
pub(crate) mod delivery_worker;
pub(crate) mod flow;

pub(crate) use app::AdminTestApp;
