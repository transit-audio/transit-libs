#![no_std]
#![forbid(unsafe_code)]

//! Structural WAVE inspection and explicit encoded-frame access.
//!
//! All byte positions are absolute, unsigned and exclusive at the upper
//! endpoint. Frame numbers remain relative to the original data payload.
//! No operation owns the input or interprets encoded sample values.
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
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod reader_guide {}
mod model;

pub use access::*;
pub use budget::*;
pub use inspect::*;
pub use model::*;
