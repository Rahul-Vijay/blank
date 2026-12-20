//! The app's side of the Blank protocol: a connection to a Blank server, and a server of
//! the app's own on this computer.

mod connection;
mod local;

pub use connection::{Connection, Notices};
pub use local::{Ended, LocalServer, Restarts, Setup};
