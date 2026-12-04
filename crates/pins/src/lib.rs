//! Legacy user pin persistence.

pub mod domain;

#[cfg(feature = "postgres")]
pub mod outbound;
