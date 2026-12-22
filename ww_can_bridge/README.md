# ww_can_bridge

A WireWeaver device that serves `ww_can_bus::Can`, such as a USB-to-CAN bridge, as a CAN interface of the host's bus.
The host then reaches the nodes behind it by WireWeaver's CAN link, as through a gs_usb adapter or SocketCAN.

The bus name is `ww_can[:SERIAL][#CHANNEL]@BITRATE[/DATA_BITRATE]`, for example `ww_can@500k` or
`ww_can:0035003A#1@1M/5M`; the device's user label works as its serial. `ww_std_cli` registers it, so `ww` takes these
names wherever it takes a CAN bus, and `ww list --can` lists them.

Read [the documentation page](../docs/ww_can_bus.md#a-can-interface-for-the-host) for what opening and closing a bus
does to the device.

Add it to a `Cargo.toml` with `ww_can_bridge = { git = "https://github.com/vhrdtech/ww_stdlib" }`.
