# node_device

The sensor node example device (`node_api`). It serves the standard library's device contract once, from constants for
what never changes and handlers for the label, the log and the indication. `examples/node` serves it over WebSocket as
`node_sim`.
