//! Library of the server: the database, loading fixtures into it and reading
//! what visitors see of a building.
//!
//! The binaries `server` and `seed` and the integration tests in
//! `crates/server/tests/` share these modules.

#![warn(missing_docs)]
#![warn(clippy::missing_docs_in_private_items)]
#![warn(clippy::missing_errors_doc)]
#![warn(clippy::missing_panics_doc)]
#![warn(clippy::unwrap_used)]
#![deny(unsafe_code)]

pub mod database;
pub mod published;
pub mod route;
pub mod search;
pub mod seed;
