pub mod error;
pub mod security;
pub mod config;
pub mod catalog;
pub mod db;
pub mod parser;
pub mod optimizer;
pub mod wms;
pub mod billing;
pub mod automation;
pub mod migration;
pub mod integrations;

pub use error::{GlassPulseError, Result};

pub const PRODUCT_NAME: &str = "GlassPulse";
pub const PRODUCT_VERSION: &str = "2.0.1";
pub const SCHEMA_VERSION: i64 = 210;
