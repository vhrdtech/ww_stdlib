//! `ww_i2c::I2cLocal`: a parent's local trait reaches an array of buses, each a plain Rust implementor, directly and
//! by path, as a host serves an adapter in its own process.
#![expect(
    clippy::unused_async_trait_impl,
    reason = "the local traits' methods are async, these test adapters answer at once"
)]

use io_i2c_api::{IoI2cLocalTestLocal, IoI2cLocalTestLocalByPath};
use std::collections::BTreeMap;
use std::sync::Mutex;
use wire_weaver::by_path::{ByPath, PathOp};
use wire_weaver::call::{CallError, Error, ErrorKind, ItemSource, ItemStream};
use wire_weaver::shrink_wrap::UNib32;
use wire_weaver::shrink_wrap::tail_bytes::TailBytesOwned;
use wire_weaver::shrink_wrap::{DeserializeShrinkWrapOwned, MaxLen};
use wire_weaver::stream::{Cursor, Positioned};
use wire_weaver::{CallContext, ValidIndicesOwned};
use ww_i2c::{
    Byte, Bytes, Count, Cycle, I2cAddress, I2cCapabilitiesOwned, I2cConfig, I2cError,
    I2cLinesState, I2cLocal, I2cOpOwned, I2cReadEnvelopeOwned, I2cReadKindOwned,
    I2cSlaveCapabilities, I2cSlaveConfig, I2cSlaveEventOwned, I2cTransactionResultOwned,
    I2cTransactionTimeRange, Index, Item, MAX_SCAN, Second,
};

/// A bus of register chips: a write sets a chip's register pointer from its first byte and stores the rest from
/// there, a read returns the registers from the pointer.
#[derive(Default)]
struct Bus {
    /// Registers and pointer of each chip, by 7-bit address.
    chips: Mutex<BTreeMap<u8, (Vec<u8>, usize)>>,
}

impl Bus {
    fn with_chip(addr: u8, registers: usize) -> Self {
        let bus = Self::default();
        bus.chips
            .lock()
            .expect("not poisoned")
            .insert(addr, (vec![0; registers], 0));
        bus
    }

    fn chip<T>(
        &self,
        addr: I2cAddress,
        f: impl FnOnce(&mut Vec<u8>, &mut usize) -> T,
    ) -> Result<T, I2cError> {
        let I2cAddress::Seven(addr) = addr else {
            return Err(I2cError::Bus);
        };
        let mut chips = self.chips.lock().expect("not poisoned");
        let (registers, pointer) = chips.get_mut(&addr.value()).ok_or(I2cError::Nack {
            op: Index::new(0),
            at: None,
        })?;
        Ok(f(registers, pointer))
    }

    fn write(&self, addr: I2cAddress, data: &[u8]) -> Result<(), I2cError> {
        self.chip(addr, |registers, pointer| {
            if let Some((&first, rest)) = data.split_first() {
                *pointer = usize::from(first);
                for (offset, byte) in rest.iter().enumerate() {
                    if let Some(register) = registers.get_mut(*pointer + offset) {
                        *register = *byte;
                    }
                }
            }
        })
    }

    fn read(&self, addr: I2cAddress, len: u16) -> Result<Vec<u8>, I2cError> {
        self.chip(addr, |registers, pointer| {
            (0..usize::from(len))
                .map(|offset| registers.get(*pointer + offset).copied().unwrap_or(0xff))
                .collect()
        })
    }
}

fn instant() -> I2cTransactionTimeRange {
    I2cTransactionTimeRange {
        start: Second::micro(0u8),
        end: Second::micro(1u8),
    }
}

fn unsupported() -> Error {
    ErrorKind::Unimplemented.into()
}

impl I2cLocal for Bus {
    async fn i2c_capabilities(&self, _cx: &CallContext) -> Result<I2cCapabilitiesOwned, Error> {
        Err(unsupported())
    }

    async fn i2c_configure(
        &self,
        _cx: &CallContext,
        _config: I2cConfig,
    ) -> Result<I2cConfig, CallError<I2cError>> {
        Err(unsupported().into())
    }

    async fn i2c_write(
        &self,
        _cx: &CallContext,
        addr: I2cAddress,
        data: MaxLen<Vec<u8>, 512>,
        _delay_after: Option<Second>,
    ) -> Result<I2cTransactionTimeRange, CallError<I2cError>> {
        self.write(addr, &data).map_err(CallError::Api)?;
        Ok(instant())
    }

    async fn i2c_read(
        &self,
        _cx: &CallContext,
        addr: I2cAddress,
        kind: I2cReadKindOwned,
        len: Bytes<u16>,
        _delay_after: Option<Second>,
    ) -> Result<I2cReadEnvelopeOwned, CallError<I2cError>> {
        if let I2cReadKindOwned::RepeatedStart { write } = kind {
            self.write(addr, &write).map_err(CallError::Api)?;
        }
        let data = self.read(addr, len.get()).map_err(CallError::Api)?;
        Ok(I2cReadEnvelopeOwned {
            duration: instant(),
            data: MaxLen::new(data).expect("len is at most 512"),
        })
    }

    async fn i2c_scan(
        &self,
        _cx: &CallContext,
    ) -> Result<MaxLen<Vec<I2cAddress>, MAX_SCAN>, CallError<I2cError>> {
        let chips = self.chips.lock().expect("not poisoned");
        let found = chips
            .keys()
            .filter_map(|&addr| I2cAddress::seven(addr))
            .collect();
        Ok(MaxLen::new(found).expect("fewer chips than MAX_SCAN"))
    }

    async fn i2c_transaction(
        &self,
        _cx: &CallContext,
        _addr: I2cAddress,
        _ops: MaxLen<Vec<I2cOpOwned>, 16>,
    ) -> Result<I2cTransactionResultOwned, CallError<I2cError>> {
        Err(unsupported().into())
    }

    async fn i2c_lines_state(&self, _cx: &CallContext) -> Result<I2cLinesState, Error> {
        Ok(I2cLinesState {
            is_scl_high: true,
            is_sda_high: true,
            scl: None,
            sda: None,
        })
    }

    async fn i2c_wiggle_clock(
        &self,
        _cx: &CallContext,
        _count: Count<Cycle, u8>,
    ) -> Result<I2cLinesState, CallError<I2cError>> {
        Err(unsupported().into())
    }

    async fn i2c_set_pullups(
        &self,
        _cx: &CallContext,
        _enabled: bool,
    ) -> Result<(), CallError<I2cError>> {
        Err(unsupported().into())
    }

    async fn i2c_pullups(&self, _cx: &CallContext) -> Result<bool, Error> {
        Ok(false)
    }

    async fn slave_capabilities(&self, _cx: &CallContext) -> Result<I2cSlaveCapabilities, Error> {
        Err(unsupported())
    }

    async fn slave_events(
        &self,
        _cx: &CallContext,
        _config: I2cSlaveConfig,
    ) -> Result<Result<((), ItemStream<Positioned<I2cSlaveEventOwned>>), I2cError>, Error> {
        Err(unsupported())
    }

    async fn slave_events_resume(
        &self,
        _cx: &CallContext,
        _cursor: Cursor,
    ) -> Result<ItemStream<Positioned<I2cSlaveEventOwned>>, Error> {
        Err(unsupported())
    }

    async fn slave_map_write(
        &self,
        _cx: &CallContext,
        _offset: Index<Byte, u32>,
        _data: MaxLen<Vec<u8>, 512>,
    ) -> Result<(), CallError<I2cError>> {
        Err(unsupported().into())
    }

    async fn slave_map_read(
        &self,
        _cx: &CallContext,
        _offset: Index<Byte, u32>,
        _len: Bytes<u16>,
    ) -> Result<MaxLen<Vec<u8>, 512>, CallError<I2cError>> {
        Err(unsupported().into())
    }

    async fn slave_answers(
        &self,
        _cx: &CallContext,
        _items: ItemSource<TailBytesOwned>,
    ) -> Result<(), Error> {
        Err(unsupported())
    }

    async fn slave_clear_answers(&self, _cx: &CallContext) -> Result<Count<Item, u32>, Error> {
        Err(unsupported())
    }
}

/// Two buses: a chip at 0x48 on the first, one at 0x50 on the second.
struct Buses([Bus; 2]);

impl Buses {
    fn new() -> Self {
        Self([Bus::with_chip(0x48, 4), Bus::with_chip(0x50, 16)])
    }
}

impl IoI2cLocalTestLocal for Buses {
    type I2C<'a> = &'a Bus;

    fn i2c(&self, index: u32) -> Result<&Bus, Error> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.0.get(index))
            .ok_or_else(|| ErrorKind::BadIndex.into())
    }

    async fn i2c_valid_indices(&self, _cx: &CallContext) -> Result<ValidIndicesOwned, Error> {
        Ok(ValidIndicesOwned::Range(UNib32(0)..UNib32(2)))
    }
}

fn seven(addr: u8) -> I2cAddress {
    I2cAddress::seven(addr).expect("a 7-bit address")
}

#[tokio::test]
async fn a_parents_local_trait_reaches_each_bus() {
    let buses = Buses::new();
    let cx = CallContext::local();
    let bus = buses.i2c(1).expect("bus 1");
    let data = MaxLen::new(vec![0x02, 0xab, 0xcd]).expect("short");
    bus.i2c_write(&cx, seven(0x50), data, None)
        .await
        .expect("written");
    let kind = I2cReadKindOwned::RepeatedStart {
        write: MaxLen::new(vec![0x02]).expect("short"),
    };
    let read = bus
        .i2c_read(&cx, seven(0x50), kind, Bytes::new(2), None)
        .await
        .expect("read");
    assert_eq!(&*read.data, &[0xab, 0xcd]);
    let nack = buses
        .i2c(0)
        .expect("bus 0")
        .i2c_write(&cx, seven(0x50), MaxLen::default(), None)
        .await;
    assert!(
        matches!(nack, Err(CallError::Api(I2cError::Nack { .. }))),
        "{nack:?}"
    );
    assert!(buses.i2c(2).is_err(), "only two buses");
}

/// Scans `bus` through the by-path dispatcher: item 0 is `i2c[]`, method 4 of `I2c` is `i2c_scan`.
async fn scan_by_path(by_path: &impl ByPath, bus: u32) -> Result<Vec<I2cAddress>, Error> {
    let answer = by_path
        .request(
            &CallContext::local(),
            &[0, bus, 4],
            PathOp::Call(Vec::new()),
        )
        .await?;
    let scanned = Result::<MaxLen<Vec<I2cAddress>, 128>, I2cError>::from_ww_bytes_owned(
        &answer.into_bytes()?,
    )
    .expect("a scan's answer decodes");
    Ok(scanned.expect("the scan finds the chips").into_inner())
}

#[tokio::test]
async fn each_bus_answers_by_path() {
    let by_path = IoI2cLocalTestLocalByPath::new(Buses::new());
    assert_eq!(
        scan_by_path(&by_path, 0).await.expect("bus 0"),
        [seven(0x48)]
    );
    assert_eq!(
        scan_by_path(&by_path, 1).await.expect("bus 1"),
        [seven(0x50)]
    );
    assert!(scan_by_path(&by_path, 2).await.is_err(), "only two buses");
}
