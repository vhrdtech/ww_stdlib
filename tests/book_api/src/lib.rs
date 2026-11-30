//! The device APIs the crate pages in `docs/` show: each page includes its marked section, so the roots it shows
//! compile.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;

// `docs/ww_i2c.md`
// --8<-- [start:i2c_adapter]
#[ww_api_root]
pub trait MyAdapter {
    ww_impl!(i2c: ww_i2c::I2c);
    ww_impl!(i2c_watch: ww_i2c::I2cWatch);
    ww_impl!(i2c_monitor: ww_i2c::I2cMonitor);
}
// --8<-- [end:i2c_adapter]

// `docs/ww_spi.md`
// --8<-- [start:spi_adapter]
#[ww_api_root]
pub trait SpiAdapter {
    ww_impl!(spi: ww_spi::Spi);
}
// --8<-- [end:spi_adapter]

// `docs/ww_onewire.md`
// --8<-- [start:onewire_adapter]
#[ww_api_root]
pub trait OneWireAdapter {
    ww_impl!(onewire: ww_onewire::OneWire);
}
// --8<-- [end:onewire_adapter]

// `docs/ww_can_bus.md`
// --8<-- [start:can_bridge]
#[ww_api_root]
pub trait Bridge {
    ww_impl!(can[]: ww_can_bus::Can);
}
// --8<-- [end:can_bridge]

// `docs/ww_can_bus_reference.md`
// --8<-- [start:analyzer]
#[ww_api_root]
pub trait Analyzer {
    ww_impl!(can: ww_can_bus::CanGroup); // can.interface[i]
    ww_impl!(can_tt[]: ww_can_bus::CanTimeTriggered); // can_tt[i] is controller i
    ww_impl!(can_xl[]: ww_can_bus::CanXl); // can_xl[i] is controller i
}
// --8<-- [end:analyzer]

// `docs/io_family.md`
// --8<-- [start:family_bridge]
#[ww_api_root]
pub trait MyBridge {
    ww_impl!(gpio: ww_gpio::Bank);
    ww_impl!(uart: ww_uart::Uart);
    ww_impl!(i2c: ww_i2c::I2c);
    ww_impl!(i2c_monitor: ww_i2c::I2cMonitor);
    ww_impl!(la: ww_logic_analyzer::LogicAnalyzer);
}
// --8<-- [end:family_bridge]

// `docs/ww_log.md`
// --8<-- [start:device]
#[ww_api_root]
pub trait MyDevice {
    ww_impl!(log: ww_log::LogDefmt);
}
// --8<-- [end:device]

// `docs/ww_signal_generator.md`
// --8<-- [start:bench]
#[ww_api_root]
pub trait MyBench {
    ww_impl!(la: ww_logic_analyzer::LogicAnalyzer);
    ww_impl!(pattern: ww_signal_generator::PatternGenerator);
    ww_impl!(dac: ww_signal_generator::WaveformGenerator);
}
// --8<-- [end:bench]

// `docs/ww_firmware_info.md`
#[ww_api_root]
pub trait Device {
    ww_impl!(firmware: ww_firmware_info::FirmwareInfo);
}
