#![forbid(unsafe_code)]

//! The house: what it knows about a home, and what it says to its screens. Each part stands in a file of its own, and
//! what it needs is handed in. Only `wire` has a connection, and only `keep` and `folder` have a file. The program around
//! them is `src/main.rs`.

pub mod asks;
pub mod book_2;
pub mod door;
pub mod door_says;
pub mod folder;
pub mod forms;
pub mod heard;
pub mod home;
pub mod inside;
pub mod invented;
pub mod keep;
pub mod line;
pub mod link;
pub mod measure;
pub mod passkey;
pub mod question;
pub mod says;
pub mod settings;
pub mod ticket;
pub mod told;
pub mod two_files;
pub mod well;
pub mod wire;
pub mod written;
