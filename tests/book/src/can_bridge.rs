use wire_weaver::prelude::*;

pub struct Server {
    pub can_rx_stream: ww_stream::tx::Counted,
    pub can_tx_credit: ww_stream::sink::SinkCredit,
    pub stream_sessions: u32,
    pub observe: ObserveState,
}

#[expect(
    clippy::unused_self,
    reason = "the generated dispatch calls every handler as a method"
)]
impl Server {
    // ---- book_api::Bridge at root ----

    fn valid_indices_root_can(&mut self) -> ValidIndices<'_> {
        ValidIndices::range_u32(0..1)
    }

    // ---- ww_can_bus::Can at can[] ----

    fn can_capabilities(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _index_chain: [ww_client_server::ResourceIndex; 1],
    ) -> RpcResult<ww_can_bus::CapabilitiesOwned> {
        Unimplemented.into()
    }

    fn can_configure(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _index_chain: [ww_client_server::ResourceIndex; 1],
        _config: ww_can_bus::CanConfig,
    ) -> RpcResult<Result<ww_can_bus::CanConfig, wire_weaver::Error<'_, ww_can_bus::CanError>>>
    {
        Unimplemented.into()
    }

    fn can_config(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _index_chain: [ww_client_server::ResourceIndex; 1],
    ) -> RpcResult<ww_can_bus::CanConfig> {
        Unimplemented.into()
    }

    fn get_can_status(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _index_chain: [ww_client_server::ResourceIndex; 1],
    ) -> GetResult<ww_can_bus::Status, CommonError<'_>> {
        Unimplemented.into()
    }

    fn can_rx(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _index_chain: [ww_client_server::ResourceIndex; 1],
    ) -> RpcResult<()> {
        RpcResult::Ready(())
    }

    fn close_can_rx(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _index_chain: [ww_client_server::ResourceIndex; 1],
    ) {
    }

    fn stream_can_rx(
        &mut self,
        _index_chain: [ww_client_server::ResourceIndex; 1],
    ) -> &mut ww_stream::tx::Counted {
        &mut self.can_rx_stream
    }

    fn credit_can_tx(
        &mut self,
        _index_chain: [ww_client_server::ResourceIndex; 1],
    ) -> &mut ww_stream::sink::SinkCredit {
        &mut self.can_tx_credit
    }

    fn sideband_can_tx(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _index_chain: [ww_client_server::ResourceIndex; 1],
        _sideband: ww_client_server::StreamSideband,
    ) -> Option<ww_client_server::StreamSideband> {
        None
    }

    fn write_can_tx(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _index_chain: [ww_client_server::ResourceIndex; 1],
        _value: ww_can_bus::TxFrameOwned,
    ) {
    }

    fn observe_state(&mut self) -> &mut ObserveState {
        &mut self.observe
    }

    fn new_stream_session(&mut self) -> u32 {
        self.stream_sessions = self.stream_sessions.wrapping_add(1);
        self.stream_sessions
    }
}

// --8<-- [start:bridge_codegen]
wire_weaver::ww_codegen!(
    book_api::Bridge for Server,
    server = true,
    omit = [
        "can.set_mode", "can.recover", "can.tx_abort", "can.tx_events", "can.bus_errors",
        "can.protocol_status", "can.bus_load", "can.detect_timing", "can.filters", "can.set_layout",
        "can.rx_buffers", "can.tx_buffers", "can.transceiver", "can.terminator", "can.test_pins"
    ],
);
// --8<-- [end:bridge_codegen]
