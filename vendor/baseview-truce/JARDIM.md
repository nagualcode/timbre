# baseview-truce, with files that can be dropped

This is [baseview-truce](https://github.com/truce-audio/baseview) 0.1.1-truce.13 (MIT or
Apache-2.0), with one addition: `src/drops.rs`, and the three lines in `src/macos/view.rs` and
`src/win/drop_target.rs` that call it.

The original tells its window when files are dragged over it and dropped, but truce-egui 6.3 does not
pass that on, so an editor never hears of them. Here they arrive as letters that no keyboard has, and
the paths are kept for the window that asks. On Linux baseview has no drag and drop at all; there
the file button is the way.

Once truce-egui hands drops to egui by itself, this folder and its `[patch.crates-io]` entry in
`Cargo.toml` can go.
