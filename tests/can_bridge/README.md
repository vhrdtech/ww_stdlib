# can_bridge

End-to-end tests of `ww_can_bridge`: a simulated board serving [`can_bridge_api`](../can_bridge_api/README.md) over the in-process transport, its channel 0 on a simulated bus of `ww_can_sim` with a node serving `uid_api`.

The tests cover a host reaching the node through the bridge, the channel's configuration and filters and their restore on close, lost frames, a bit-rate switch and an unplugged board. They also cover sent frames, frames taken back too late or in time, and a board without `tx_events` or `tx_abort`.

Run: `cargo nextest run -p can_bridge`
