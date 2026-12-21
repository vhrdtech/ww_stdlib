//! `ww_can_bridge` end to end: a simulated USB-to-CAN bridge board ([board]) serves `can_bridge_api` in process,
//! its channel 0 a node of a `ww_can_sim` bus; a node behind it ([node]) serves `uid_api` on the same bus. The tests
//! in `tests/it` open the board as a host's CAN interface and reach the node through it.
//!
//! Both run on the test's `LocalSet` (`ww_device`'s server is not `Send`) on tokio's paused clock.

pub mod board;
pub mod node;
