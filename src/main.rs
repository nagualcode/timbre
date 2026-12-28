//! Standalone application entry point for TonBau.

use tonbau::Plugin;

fn main() {
    truce_standalone::run::<Plugin>();
}
