# stdlib_evolution

Checks every API crate of this repository against its `api_snapshots/`, one test per crate. A change that breaks the wire format of a published API fails here.

Run: `cargo nextest run -p stdlib_evolution`
