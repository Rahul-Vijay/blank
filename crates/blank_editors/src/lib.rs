//! Blank's editors for Excel, Word and PDF files: getting one onto this computer, starting it, and talking to it.

pub mod fetch;

pub use fetch::{FetchOutcome, current_target, installed, list_address};
