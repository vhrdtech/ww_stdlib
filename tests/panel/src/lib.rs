//! End-to-end tests of `ww_panel`: a client finds the panels of a device, reads their descriptions from the pieces the
//! device sends out of flash, follows the values of an open panel and acts on it.
#[cfg(test)]
mod tests {
    use exact_units::units::TABLE;
    use std::sync::{Arc, Mutex};
    use tests_common::TestDevice;
    use wire_weaver::prelude::*;
    use ww_client_server::ResourceIndex;
    use ww_client_server::StreamSideband;
    use ww_error::CommonError;
    use ww_panel::{
        ActError, Batch, BatchOwned, Change, ChangeOwned, Event, EventNumber, EventOwned, Index,
        Origin, PanelHash, PanelInfo, PanelOwned, Revision, StoredPanel, UseIndex, Value,
        ValueOwned,
    };

    include!(concat!(env!("OUT_DIR"), "/fan.rs"));
    include!(concat!(env!("OUT_DIR"), "/heater.rs"));

    /// Both are in the flash of the device; nothing copies them.
    static PANELS: [StoredPanel; 2] = [FAN, HEATER];

    fn panel_at([at]: [ResourceIndex; 1]) -> &'static StoredPanel {
        // the dispatch refuses an index that valid_indices does not name
        PANELS.get(at.get().0 as usize).expect("a valid index")
    }

    /// What the tests see of the device.
    #[derive(Default)]
    struct Seen {
        events: Vec<EventOwned>,
        pieces: Vec<usize>,
    }

    mod full_server {
        use super::*;
        use tests_common::TestProcessEventsAsync;
        use wire_weaver::EventOut;

        #[derive(Default)]
        pub struct Server {
            pub seen: Arc<Mutex<Seen>>,
            /// The description that goes out now, and how much of it is sent.
            pub sending: Option<(u32, usize)>,
            pub open: [bool; 2],
            /// An open or an event changed something that is not sent yet.
            pub changed: Option<u32>,
            pub last: Option<EventNumber>,
        }

        #[expect(
            clippy::unused_self,
            clippy::unused_async,
            clippy::unused_async_trait_impl,
            reason = "the generated dispatch calls every handler as an async method"
        )]
        impl Server {
            fn valid_indices_root_panels_panel(&mut self) -> ValidIndices<'_> {
                ValidIndices::range_u32(0..PANELS.len() as u32)
            }

            fn valid_indices_root_panels_description(&mut self) -> ValidIndices<'_> {
                ValidIndices::range_u32(0..PANELS.len() as u32)
            }

            fn valid_indices_root_panels_changes(&mut self) -> ValidIndices<'_> {
                ValidIndices::range_u32(0..PANELS.len() as u32)
            }

            // --8<-- [start:serve]
            async fn get_panels_panel(
                &mut self,
                _cx: &mut Context<'_, impl EventOut>,
                index: [ResourceIndex; 1],
            ) -> GetResult<PanelInfo<'_>, CommonError<'_>> {
                GetResult::Value(panel_at(index).info().expect("smaller than 4 GiB"))
            }

            async fn panels_description(
                &mut self,
                _cx: &mut Context<'_, impl EventOut>,
                [index]: [ResourceIndex; 1],
            ) -> RpcResult<()> {
                self.sending = Some((index.get().0, 0));
                Ready(())
            }

            async fn close_panels_description(
                &mut self,
                _cx: &mut Context<'_, impl EventOut>,
                _index: [ResourceIndex; 1],
            ) {
                self.sending = None;
            }

            /// The event loop calls it while there is room for an event: one piece each time, straight from flash.
            async fn send_piece(&mut self, out: &mut impl EventOut) {
                let Some((index, sent)) = self.sending else {
                    return;
                };
                let to = api_impl::stream_data_ser().panels();
                if let Some(piece) = PANELS[index as usize].pieces().nth(sent) {
                    to.description_send(index, piece, out)
                        .await
                        .expect("a piece fits an event");
                    self.sending = Some((index, sent + 1));
                    self.seen.lock().unwrap().pieces.push(piece.len());
                } else {
                    to.description_sideband_send(index, StreamSideband::Close, out)
                        .await
                        .expect("a close fits an event");
                    self.sending = None;
                }
            }
            // --8<-- [end:serve]

            async fn sideband_panels_description(
                &mut self,
                _cx: &mut Context<'_, impl EventOut>,
                _index: [ResourceIndex; 1],
                _cmd: StreamSideband,
            ) -> Option<StreamSideband> {
                None
            }

            async fn panels_changes(
                &mut self,
                _cx: &mut Context<'_, impl EventOut>,
                [index]: [ResourceIndex; 1],
            ) -> RpcResult<()> {
                self.open[index.get().0 as usize] = true;
                self.changed = Some(index.get().0);
                self.last = None;
                Ready(())
            }

            async fn close_panels_changes(
                &mut self,
                _cx: &mut Context<'_, impl EventOut>,
                [index]: [ResourceIndex; 1],
            ) {
                self.open[index.get().0 as usize] = false;
            }

            async fn sideband_panels_changes(
                &mut self,
                _cx: &mut Context<'_, impl EventOut>,
                _index: [ResourceIndex; 1],
                _cmd: StreamSideband,
            ) -> Option<StreamSideband> {
                None
            }

            async fn send_changes(&mut self, out: &mut impl EventOut) {
                let Some(index) = self.changed.take() else {
                    return;
                };
                let presses = self.seen.lock().unwrap().events.len() as u32;
                let batch = Batch {
                    revision: Revision::new(0),
                    seen: self.last,
                    full: self.last.is_none(),
                    changes: RefVec::Slice {
                        slice: &[Change::Value {
                            of: UseIndex::new(0),
                            value: Value::Bool(presses > 0),
                        }],
                    },
                };
                api_impl::stream_data_ser()
                    .panels()
                    .changes_send(index, &batch, out)
                    .await
                    .expect("a batch fits an event");
            }

            async fn panels_act(
                &mut self,
                _cx: &mut Context<'_, impl EventOut>,
                panel: Index<ww_panel::PanelEntry, u8>,
                event: Event<'_>,
            ) -> RpcResult<Result<(), wire_weaver::Error<'_, ActError<'_>>>> {
                if self.open.get(usize::from(panel.get())) != Some(&true) {
                    return Ready(Err(ActError::NotOpen.into()));
                }
                if event.node != "start" {
                    return Ready(Err(ActError::NoSuchNode.into()));
                }
                self.last = Some(event.number);
                self.changed = Some(u32::from(panel.get()));
                self.seen.lock().unwrap().events.push(EventOwned {
                    number: event.number,
                    node: event.node.into(),
                    what: ww_panel::ActOwned::Press,
                });
                Ready(Ok(()))
            }
        }

        #[expect(
            clippy::unused_async_trait_impl,
            reason = "the generated process_shared_bytes and process_shared_from answer at once; the backend trait awaits them"
        )]
        pub mod api_impl {
            wire_weaver::ww_codegen!(
                panel_api :: PanelTest for super::Server,
                server = true, no_alloc = true, use_async = true,
                method_model = "_=immediate",
                property_model = "_=get_set",
            );
        }

        impl TestProcessEventsAsync for Server {
            type Medium = ();

            async fn process_request_from<'a>(
                &mut self,
                origin: &wire_weaver::CallContext,
                bytes: &[u8],
                scratch: &'a mut [u8],
                out: &mut impl EventOut,
                medium: (),
            ) -> Result<&'a [u8], ShrinkWrapError> {
                self.process_request_from(origin, bytes, scratch, out, medium)
                    .await
            }

            async fn poll(&mut self, out: &mut impl EventOut, _now_ms: u64) {
                self.send_piece(out).await;
                self.send_changes(out).await;
            }
        }
    }

    /// A device whose panels bind only to its own API: it leaves the live values out.
    mod plain_server {
        use super::*;
        use tests_common::TestProcessEvents;
        use wire_weaver::BlockingEventOut;

        pub struct Server;

        #[expect(
            clippy::unused_self,
            reason = "the generated dispatch calls every handler as a method"
        )]
        impl Server {
            fn valid_indices_root_panels_panel(&mut self) -> ValidIndices<'_> {
                ValidIndices::range_u32(0..1)
            }

            fn valid_indices_root_panels_description(&mut self) -> ValidIndices<'_> {
                ValidIndices::range_u32(0..1)
            }

            fn get_panels_panel(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                index: [ResourceIndex; 1],
            ) -> GetResult<PanelInfo<'_>, CommonError<'_>> {
                GetResult::Value(panel_at(index).info().expect("smaller than 4 GiB"))
            }

            fn panels_description(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                _index: [ResourceIndex; 1],
            ) -> RpcResult<()> {
                Ready(())
            }

            fn close_panels_description(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                _index: [ResourceIndex; 1],
            ) {
            }

            fn sideband_panels_description(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                _index: [ResourceIndex; 1],
                _cmd: StreamSideband,
            ) -> Option<StreamSideband> {
                None
            }
        }

        pub mod api_impl {
            wire_weaver::ww_codegen!(
                panel_api :: PanelTest for super::Server,
                server = true, no_alloc = true, use_async = false,
                method_model = "_=immediate",
                property_model = "_=get_set",
                omit = ["panels.live"],
            );
        }

        impl TestProcessEvents for Server {
            type Medium = ();

            fn process_request_from<'a>(
                &mut self,
                origin: &wire_weaver::CallContext,
                bytes: &[u8],
                scratch: &'a mut [u8],
                out: &mut impl BlockingEventOut,
                medium: (),
            ) -> Result<&'a [u8], ShrinkWrapError> {
                self.process_request_from(origin, bytes, scratch, out, medium)
            }
        }
    }

    mod std_client {
        use wire_weaver_client::{ClientConfig, Commander, WwClient};

        pub struct StdClient {
            pub cmd: Commander,
        }

        impl WwClient for StdClient {
            fn default_config() -> ClientConfig {
                ClientConfig::default()
            }

            fn try_from_cmd(cmd: Commander) -> Result<Self, wire_weaver_client::Error> {
                Ok(Self { cmd })
            }
        }

        mod api_client {
            wire_weaver::ww_codegen!(
                panel_api :: PanelTest for super::StdClient,
                client = "std_client",
            );
        }
    }

    use std_client::StdClient;

    async fn connect(device: &TestDevice) -> StdClient {
        StdClient::config(|c| {
            c.in_process_path(device.path())
                .resolver(tests_common::resolver())
        })
        .connect()
        .await
        .expect("connect")
    }

    fn start(path: &str) -> (TestDevice, Arc<Mutex<Seen>>) {
        tracing_subscriber::fmt::try_init().ok();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let device = tests_common::start_device_async(
            path,
            full_server::Server {
                seen: seen.clone(),
                ..Default::default()
            },
            panel_api::PANEL_TEST_FULL_GID,
            panel_api::PANEL_TEST_WIRE_VERSION,
            tests_common::api!(full_server::api_impl),
        );
        (device, seen)
    }

    // --8<-- [start:fetch]
    /// Reads the description of a panel, unless `known` holds its hash.
    async fn fetch(client: &StdClient, at: u32, known: &[PanelHash]) -> Option<PanelOwned> {
        let info = client.panels().read_panel(at).read().await.unwrap();
        if known.contains(&info.hash) {
            return None;
        }
        let mut pieces = client.panels().description(at).call().await.unwrap();
        let bytes = pieces.recv_all_bytes().await.unwrap();
        assert_eq!(bytes.len(), info.size.get() as usize);
        assert_eq!(PanelHash::of(&bytes), info.hash);
        let panel = PanelOwned::from_ww_bytes_owned(&bytes).unwrap();
        ww_panel::check(&bytes, Origin::Device, &TABLE).unwrap();
        Some(panel)
    }
    // --8<-- [end:fetch]

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn descriptions_arrive_in_pieces() {
        let (device, seen) = start("panel/pieces");
        let client = connect(&device).await;
        for (at, stored) in (0..).zip(&PANELS) {
            seen.lock().unwrap().pieces.clear();
            let panel = fetch(&client, at, &[]).await.unwrap();
            assert_eq!(
                (panel.id.as_str(), panel.title.as_str()),
                (stored.id, stored.title)
            );
            let pieces = seen.lock().unwrap().pieces.clone();
            assert!(pieces.len() > 1, "{pieces:?}");
            assert!(
                pieces
                    .iter()
                    .all(|p| *p <= ww_panel::limits::DESCRIPTION_PIECE)
            );
            assert_eq!(pieces.iter().sum::<usize>(), stored.bytes.len());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_known_hash_needs_no_description() {
        let (device, seen) = start("panel/hash");
        let client = connect(&device).await;
        assert_eq!(fetch(&client, 0, &[FAN.hash]).await, None);
        assert_eq!(seen.lock().unwrap().pieces, []);
        assert!(
            client.panels().read_panel(2).read().await.is_err(),
            "there are two"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_open_panel_is_live() {
        let (device, seen) = start("panel/live");
        let client = connect(&device).await;
        let press = |number| EventOwned {
            number: EventNumber::new(number),
            node: "start".into(),
            what: ww_panel::ActOwned::Press,
        };
        let batch = |seen: Option<u32>, value| BatchOwned {
            revision: Revision::new(0),
            seen: seen.map(EventNumber::new),
            full: seen.is_none(),
            changes: vec![ChangeOwned::Value {
                of: UseIndex::new(0),
                value: ValueOwned::Bool(value),
            }],
        };
        let act = async |event| client.panels().act(Index::new(0), event).call().await;

        assert!(
            act(press(1))
                .await
                .unwrap_err()
                .to_string()
                .contains("not open")
        );
        let mut changes = client.panels().changes(0).call().await.unwrap();
        assert_eq!(changes.recv().await.unwrap(), batch(None, false));
        act(press(2)).await.unwrap();
        assert_eq!(changes.recv().await.unwrap(), batch(Some(2), true));
        assert_eq!(seen.lock().unwrap().events, [press(2)]);

        let other = EventOwned {
            node: "rpm".into(),
            ..press(3)
        };
        let refused = act(other).await.unwrap_err().to_string();
        assert!(refused.contains("no such control"), "{refused}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_device_may_leave_the_live_values_out() {
        let device = tests_common::start_device(
            "panel/plain",
            plain_server::Server,
            panel_api::PANEL_TEST_FULL_GID,
            panel_api::PANEL_TEST_WIRE_VERSION,
            tests_common::api!(plain_server::api_impl),
        );
        let client = connect(&device).await;
        let info = client.panels().read_panel(0).read().await.unwrap();
        assert_eq!((info.id.as_str(), info.hash), (FAN.id, FAN.hash));
        assert!(client.panels().changes(0).call().await.is_err());
    }
}
