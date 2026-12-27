//! Portable components shared with the desktop binary. No display, OS service,
//! event loop or process launcher. See include/argus_core.h for ownership.
mod abi;
pub mod document;
pub mod forge_signal;
pub mod geometry;
pub mod master;
pub mod model_benchmark;
pub mod schedule;
use sha2::{Digest, Sha256};
pub fn sha(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
pub mod predictor;
