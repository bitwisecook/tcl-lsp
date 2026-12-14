// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
// SPDX-License-Identifier: MIT

//! Native iControl REST transport, protocol adapter and checked appliance operations.

#[cfg(not(target_family = "wasm"))]
pub mod api;
#[cfg(not(target_family = "wasm"))]
pub mod appliance;
pub mod application;
pub mod archive;
pub mod bindings;
pub mod estate;
pub mod lifecycle;
pub mod managed;
#[cfg(not(target_family = "wasm"))]
pub mod objects;
pub mod profile;
#[cfg(not(target_family = "wasm"))]
pub mod routes;
#[cfg(all(not(target_family = "wasm"), feature = "ssh"))]
pub mod ssh;
#[cfg(not(target_family = "wasm"))]
pub mod transport;

#[cfg(not(target_family = "wasm"))]
mod response;

#[cfg(not(target_family = "wasm"))]
pub use ureq::http;
