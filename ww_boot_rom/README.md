# ww_boot_rom

Firmware updates through a chip's boot ROM, following the device there and back. It covers the RP2040 / RP2350 boot ROM
in BOOTSEL mode over PICOBOOT (`picoboot_host`) and the STM32 system bootloader over DfuSe (`stm32_dfu_host`). The
waiting is `wire_weaver_client::follow`; this crate knows the boot ROMs' USB ids and protocols. `ww dfu rp` and `ww dfu
stm32` (`ww_std_cli`) are built on it.

Documentation: the WireWeaver book, "Following a reboot" (`docs/advanced/follow_reboot.md` in wire_weaver), and `docs/cli_dfu.md` for `ww dfu rp` and `ww dfu stm32`.
