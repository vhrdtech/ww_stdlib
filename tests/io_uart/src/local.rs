//! `ww_uart::UartLocal`: a parent's local trait reaches an array of ports, each a plain Rust implementor, directly and
//! by path, as a host serves an adapter in its own process.
#![expect(
    clippy::unused_async_trait_impl,
    reason = "the local traits' methods are async, these test adapters answer at once"
)]

use io_uart_api::{IoUartLocalTestLocal, IoUartLocalTestLocalByPath};
use wire_weaver::by_path::{ByPath, PathOp};
use wire_weaver::call::{Error, ErrorKind, ItemSource, ItemStream};
use wire_weaver::shrink_wrap::tail_bytes::TailBytesOwned;
use wire_weaver::shrink_wrap::{DeserializeShrinkWrapOwned, UNib32};
use wire_weaver::stream::{Cursor, Positioned};
use wire_weaver::{CallContext, ValidIndicesOwned};
use ww_si::{Bytes, Second};
use ww_uart::{
    CapabilitiesOwned, MonitorChunkOwned, MonitorConfig, Pin, RxChunkOwned, UartConfig, UartLocal,
};

/// A port whose transmit queue holds `pending` bytes.
struct Port {
    pending: u32,
}

fn unsupported() -> Error {
    ErrorKind::Unimplemented.into()
}

impl UartLocal for Port {
    async fn rx(&self, _cx: &CallContext) -> Result<ItemStream<Positioned<RxChunkOwned>>, Error> {
        Err(unsupported())
    }

    async fn rx_resume(
        &self,
        _cx: &CallContext,
        _cursor: Cursor,
    ) -> Result<ItemStream<Positioned<RxChunkOwned>>, Error> {
        Err(unsupported())
    }

    async fn tx(&self, _cx: &CallContext, _items: ItemSource<TailBytesOwned>) -> Result<(), Error> {
        Err(unsupported())
    }

    async fn capabilities(&self, _cx: &CallContext) -> Result<CapabilitiesOwned, Error> {
        Err(unsupported())
    }

    async fn configure(&self, _cx: &CallContext, config: UartConfig) -> Result<UartConfig, Error> {
        Ok(config)
    }

    async fn set_pin_level(
        &self,
        _cx: &CallContext,
        _pin: Pin,
        _is_high: bool,
    ) -> Result<(), Error> {
        Err(unsupported())
    }

    async fn send_break(&self, _cx: &CallContext, _duration: Second) -> Result<(), Error> {
        Err(unsupported())
    }

    async fn tx_pending(&self, _cx: &CallContext) -> Result<Bytes<u32>, Error> {
        Ok(Bytes::new(self.pending))
    }

    async fn monitor(
        &self,
        _cx: &CallContext,
        _config: MonitorConfig,
    ) -> Result<(MonitorConfig, ItemStream<Positioned<MonitorChunkOwned>>), Error> {
        Err(unsupported())
    }

    async fn monitor_resume(
        &self,
        _cx: &CallContext,
        _cursor: Cursor,
    ) -> Result<ItemStream<Positioned<MonitorChunkOwned>>, Error> {
        Err(unsupported())
    }
}

/// Two ports, 3 and 7 bytes waiting to be sent.
struct Ports([Port; 2]);

impl Ports {
    fn new() -> Self {
        Self([Port { pending: 3 }, Port { pending: 7 }])
    }
}

impl IoUartLocalTestLocal for Ports {
    type Uart<'a> = &'a Port;

    fn uart(&self, index: u32) -> Result<&Port, Error> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.0.get(index))
            .ok_or_else(|| ErrorKind::BadIndex.into())
    }

    async fn uart_valid_indices(&self, _cx: &CallContext) -> Result<ValidIndicesOwned, Error> {
        Ok(ValidIndicesOwned::Range(UNib32(0)..UNib32(2)))
    }
}

#[tokio::test]
async fn a_parents_local_trait_reaches_each_port() {
    let ports = Ports::new();
    let cx = CallContext::local();
    let pending = ports
        .uart(1)
        .expect("port 1")
        .tx_pending(&cx)
        .await
        .expect("pending");
    assert_eq!(pending, Bytes::new(7));
    assert!(ports.uart(2).is_err(), "only two ports");
}

/// The bytes pending on `port` through the by-path dispatcher: item 0 is `uart[]`, method 6 of `Uart` is
/// `tx_pending`.
async fn pending_by_path(by_path: &impl ByPath, port: u32) -> Result<Bytes<u32>, Error> {
    let answer = by_path
        .request(
            &CallContext::local(),
            &[0, port, 6],
            PathOp::Call(Vec::new()),
        )
        .await?;
    Ok(Bytes::<u32>::from_ww_bytes_owned(&answer.into_bytes()?).expect("the answer decodes"))
}

#[tokio::test]
async fn each_port_answers_by_path() {
    let by_path = IoUartLocalTestLocalByPath::new(Ports::new());
    assert_eq!(
        pending_by_path(&by_path, 0).await.expect("port 0"),
        Bytes::new(3)
    );
    assert_eq!(
        pending_by_path(&by_path, 1).await.expect("port 1"),
        Bytes::new(7)
    );
    assert!(
        pending_by_path(&by_path, 2).await.is_err(),
        "only two ports"
    );
}
