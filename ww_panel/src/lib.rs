//! Panels of modules and devices (STD-153): what a panel is made of, how it is stored and how it is checked.
//!
//! A [`Panel`] first lists what it [uses](Use), then its [nodes](Node): a flat list in drawing order, each with an id
//! and the number of its parent. Its bytes are these types as WireWeaver writes them, stored plain. A program reads
//! them into a [`Panel`], and firmware walks them in flash with a [`PanelReader`], one node at a time.
//!
//! Every type can grow: a reader skips a kind of node it doesn't know by its stored length, see
//! [`Node::is_understood`]. The limits are in [`limits`], and [`check()`] judges bytes from anywhere against them.
//!
//! A device serves its panels with the trait [`Panels`]. `ww_panel_kdl` reads and writes panels as text.
#![cfg_attr(not(feature = "std"), no_std)]

pub mod check;
pub mod limits;
mod live;
mod reader;
mod serve;
mod text;
mod types;

pub use check::{Origin, PanelError, check, check_batch, check_event};
pub use limits::{Limit, OverLimit, RateGate};
pub use live::*;
pub use reader::{Drawn, DrawnNodes, Items, PanelHead, PanelReader, StoredNode};
pub use serve::*;
pub use text::{TextFault, check_id, check_path, check_text, is_hidden};
pub use types::*;
/// Why bytes are no panel: what the reader found where it stopped.
pub use ww_api::shrink_wrap::Error as ReadError;
pub use ww_si::{Bytes, Count, Index, Millis};
