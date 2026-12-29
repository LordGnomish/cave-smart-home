#![forbid(unsafe_code)]

//! The house: what it knows about a home, and what it says to its screens. Each part stands in a file of its own, with
//! no network, no clock and no file. The program around them comes later.

pub mod heard;
pub mod home;
pub mod question;
pub mod line;
pub mod says;
pub mod keep;
pub mod wire;
