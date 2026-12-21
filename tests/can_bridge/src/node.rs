//! A node behind the bridge: `uid_api` served on the bus link of a `ww_can_sim` node.

use tokio::task::JoinHandle;
use wire_weaver::prelude::*;
use wire_weaver_client::in_process::TokioClock;
use ww_can_sim::{Driver, Filter, Id, Node, NodeConfig};
use ww_device::can::{CanFilter, CanSink, CanSource};
use ww_device::transport::RxFramer;
use ww_device::{FramedRx, FramedTx, LinkConfig};
use ww_link::CanFraming;
use ww_link::can::{CanNodeId, CanSender};
use ww_uid::{UidKind, UidSource, UniqueId};

/// The node's only id: what a test reads through the bridge.
pub const CHIP: [u8; 8] = [0xe6, 0x61, 0xa4, 0x10, 0x43, 0x1b, 0x6d, 0x2f];

/// The longest message the node takes.
const MESSAGE_MAX: usize = 512;

/// Attaches a node to `bus` that receives frames to `id` only, as a controller's filters set it.
///
/// # Panics
///
/// Never: the bus link's filters are 29 bits wide.
pub fn attach(bus: &ww_can_sim::Bus, id: CanNodeId) -> Node {
    let filters = [CanFilter::to_node(id), CanFilter::MULTICAST]
        .iter()
        .map(|f| Filter::new(Id::extended(f.id).expect("29 bits"), f.mask))
        .collect();
    bus.attach(NodeConfig {
        filters,
        ..NodeConfig::default()
    })
}

/// Serves `uid_api` as node `id` on `node`, on the test's `LocalSet`.
pub fn start(node: Node, id: CanNodeId) -> JoinHandle<()> {
    tokio::task::spawn_local(async move {
        let (mut frame, mut assembly) = ([0; 8], [0; 3 * MESSAGE_MAX + 8]);
        let (mut scratch, mut event_scratch) = ([0; MESSAGE_MAX], [0; MESSAGE_MAX]);
        let config = LinkConfig::new(
            uid_api::UID_TEST_FULL_GID,
            uid_api::UID_TEST_WIRE_VERSION,
            api_impl::api_hash(),
            api_impl::image_facts(),
            ww_client_server::COMPACT_VERSION,
        );
        let source = CanSource::<_, 64, 3>::new(Driver::new(node.clone()), id);
        let sink = CanSink::<_, CanFraming>::new(Driver::new(node), id);
        let rx = FramedRx::<_, _, RxFramer<'_, CanFraming, CanSender, 3>>::with_slots(
            source,
            &mut assembly,
            MESSAGE_MAX,
        );
        let mut server = ww_device::Server::new(
            config,
            FramedTx::new(sink, &mut frame),
            rx,
            TokioClock::new(),
            &mut scratch,
            &mut event_scratch,
        );
        let mut node = Server;
        loop {
            let ready = server.wait().await;
            _ = server.handle(ready, &mut node).await;
        }
    })
}

/// The node's server: its only item is a constant.
struct Server;

impl api_impl::UidTestConsts for Server {
    fn uid_ids(&self) -> MaxLen<RefVec<'_, UniqueId<'_>>, 4> {
        const IDS: &[UniqueId<'static>] = &[UniqueId {
            kind: UidKind::ChipUnique,
            source: UidSource::InternalIc,
            value: MaxLen::new_unchecked(RefVec::Slice { slice: &CHIP }),
        }];
        MaxLen::new_unchecked(RefVec::Slice { slice: IDS })
    }
}

impl wire_weaver::WireWeaverAsyncApiBackend for Server {
    type Medium = ();
    type Lock = wire_weaver::CriticalSectionRawMutex;

    async fn process_bytes<'a>(
        &mut self,
        origin: &wire_weaver::CallContext,
        out: &mut wire_weaver::EventQueue<'_, Self::Lock>,
        medium: (),
        data: &[u8],
        scratch: &'a mut [u8],
    ) -> Result<&'a [u8], ShrinkWrapError> {
        self.process_request_from(origin, data, scratch, out, medium)
            .await
    }

    fn version(&self) -> wire_weaver::ww_version::FullVersion<'_> {
        uid_api::UID_TEST_FULL_GID
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "the generated process_shared_bytes and process_shared_from answer at once; the backend trait awaits them"
)]
mod api_impl {
    wire_weaver::ww_codegen!(
        uid_api :: UidTest for super::Server,
        server = true, no_alloc = true, use_async = true,
        method_model = "_=immediate",
        property_model = "_=get_set",
        const_model = "IDS=fn",
    );
}
