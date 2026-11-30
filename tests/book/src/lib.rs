//! Servers of the APIs in `book_api`, with the `ww_codegen!` calls the crate pages in `docs/` show. Every handler
//! answers `Unimplemented`: the servers show what a call needs, not a driver.

/// `docs/ww_can_bus.md`: a simple node, with the six required items of `Can`.
pub mod can_bridge;
/// `docs/ww_spi.md`: an adapter without monitoring hardware.
pub mod spi_adapter;
