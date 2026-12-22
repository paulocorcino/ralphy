//! Pure parsers and converters of system data, compiled on every system so
//! the tests of each run on recorded data anywhere. Only `sys` calls the
//! system.

pub mod linux;
pub mod macos;
pub mod windows;
