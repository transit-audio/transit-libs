#![no_std]
#![forbid(unsafe_code)]

//! Structural WAVE inspection, encoded-frame access and plain [writer] output.
//!
//! All byte positions are absolute, unsigned and exclusive at the upper
//! endpoint. Frame numbers remain relative to the original data payload.
//! The reader borrows input and leaves sample decoding to the caller.
//!
//! Inspection borrows caller-provided descriptor, table and finding arrays.
//! Submitted input windows are borrowed only during the submission.
//! A completed clean inspection can issue an independent selection.
//! Each cursor borrows its own staging storage.
//!
//! The caller must maintain revision identity and the truth of all storage
//! confirmations. A confirmed exclusive end promises contiguous storage
//! from the inspection base. A temporary window boundary is never EOF.
//!
//! This library implements a limited structural profile. A finding does not
//! by itself establish corruption outside that profile.
//!
//! Diagnostic enums may gain variants. Downstream exhaustive matches
//! on those enums must include a fallback arm.
//! Returned evidence records may gain fields. Downstream destructuring
//! must allow additional fields with .. where required.
//! Use the supplied storage initializers for caller-owned record arrays.
//! Configure limits and inspect charges through their public methods.

mod access;
mod budget;
mod inspect;
mod model;
pub mod writer;

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod guide {}

pub use access::*;
pub use budget::*;
pub use inspect::*;
pub use model::*;
