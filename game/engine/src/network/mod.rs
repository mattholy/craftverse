//! Transport-neutral contracts shared by the native and browser hosts.
mod protocol;
pub use protocol::*;
mod authority;
pub use authority::*;
mod replica;
pub use replica::*;
mod simulator;
pub use simulator::*;
mod transport;
pub use transport::*;
mod storage;
pub use storage::*;
mod identity;
pub use identity::*;
mod prediction;
pub use prediction::*;
mod interpolation;
pub use interpolation::*;

const MAX_INPUT_AGE: u64 = 12;
mod pacing;
pub use pacing::*;
