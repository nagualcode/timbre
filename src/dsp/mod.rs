//! What happens between one sound and the other.
//!
//! - [`pitch`]: how high is it?
//! - [`path`]: … and is it still the same note?
//! - [`loud`]: how loud is that to an ear?
//! - [`ear`]: the three together, following the player;
//! - [`gesture`]: when a note began, and which way its loudness is going;
//! - [`voice`]: harmonics and noise, as the model says;
//! - [`engine`]: everything in its order, and in time.

pub mod ear;
pub mod engine;
pub mod gesture;
pub mod loud;
pub mod path;
pub mod pitch;
pub mod quick;
pub mod voice;
