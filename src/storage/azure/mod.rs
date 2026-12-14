//! "Sign in with Microsoft" and browsing every storage account it can reach.

pub mod arm;
pub mod auth;
pub mod session;

pub use session::AzureSession;
