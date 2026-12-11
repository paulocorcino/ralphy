//! The tray: an icon with a menu that starts the daemon, opens the ADE and
//! stops both (ADR-0097). `ralphy-cli` wires it and gives it the owner of
//! each fact; this crate depends on no other workspace crate.

pub mod browser;
pub mod controller;
pub mod icon;
