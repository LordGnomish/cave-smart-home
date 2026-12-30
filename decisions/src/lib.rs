// SPDX-License-Identifier: Apache-2.0
//! What Rattle proves, as plain Rust. The files are made by scripts/plain_rust.py, and README.md says how.

#![forbid(unsafe_code)]

#[rustfmt::skip]
#[allow(clippy::complexity, clippy::style)]
pub mod answer;

#[rustfmt::skip]
#[allow(clippy::complexity, clippy::style)]
pub mod command;

#[rustfmt::skip]
#[allow(clippy::complexity, clippy::style)]
pub mod hue_lamp;

#[rustfmt::skip]
#[allow(clippy::complexity, clippy::style)]
pub mod json;

#[rustfmt::skip]
#[allow(clippy::complexity, clippy::style)]
pub mod hue;
