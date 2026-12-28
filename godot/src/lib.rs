//! Rutline's own bike, ground and files, drawn by Godot.
mod auto;
mod dust;
mod game;
mod grass;
mod ground;
mod keys;
mod make;
mod over;
mod paint;
mod props;
mod rider;
mod scene;
mod smooth;
mod soil;

struct Add;

#[godot::prelude::gdextension]
unsafe impl godot::prelude::ExtensionLibrary for Add {}
