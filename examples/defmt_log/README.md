# defmt_log

Host side of the defmt log example: a client of `defmt_log_api` over USB that prints the device's defmt log.

The firmware is `examples_mcu/rp2` (`rp2_usb_log`); its API is [`defmt_log_api`](../defmt_log_api/README.md). Run the examples of this crate with `cargo run -p defmt_log --example <name>`; `ls examples/defmt_log/examples` lists them.
