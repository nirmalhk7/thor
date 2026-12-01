//! Thor's embedded browser and memory-only browsing session.

pub mod session;

#[cfg(any(test, feature = "cef-runtime"))]
mod identities;

#[cfg(feature = "cef-runtime")]
pub mod cef;
