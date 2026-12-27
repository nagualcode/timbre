//! How it learns. Nothing here runs on the audio thread.
//!
//! - [`hear`]: takes a recording apart, one moment after the other;
//! - [`fit`]: finds the map and the body that explain those moments;
//! - [`train`]: teaches the net what they left unexplained;
//! - [`teacher`]: the thread that does all this while somebody plays.

pub mod fit;
pub mod hear;
pub mod solve;
pub mod teacher;
pub mod train;
