use wire_weaver::prelude::*;

pub struct Server {
    pub spi_slave_frames_stream: ww_stream::tx::Counted,
    pub spi_slave_answers_credit: ww_stream::sink::SinkCredit,
    pub stream_sessions: u32,
}

#[expect(
    clippy::unused_self,
    reason = "the generated dispatch calls every handler as a method"
)]
impl Server {
    // ---- book_api::SpiAdapter at root ----

    // ---- ww_spi::Spi at spi ----

    fn spi_transfer(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _data: wire_weaver::shrink_wrap::MaxLen<Vec<u8>, 512>,
    ) -> RpcResult<
        Result<
            wire_weaver::shrink_wrap::MaxLen<Vec<u8>, 512>,
            wire_weaver::Error<'_, ww_spi::SpiError>,
        >,
    > {
        Unimplemented.into()
    }

    fn spi_transaction(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _ops: wire_weaver::shrink_wrap::MaxLen<Vec<ww_spi::SpiOpOwned>, 16>,
    ) -> RpcResult<
        Result<
            wire_weaver::shrink_wrap::MaxLen<Vec<u8>, 512>,
            wire_weaver::Error<'_, ww_spi::SpiError>,
        >,
    > {
        Unimplemented.into()
    }

    fn spi_write(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _data: wire_weaver::shrink_wrap::MaxLen<Vec<u8>, 512>,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ww_spi::SpiError>>> {
        Unimplemented.into()
    }

    fn spi_capabilities(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
    ) -> RpcResult<ww_spi::SpiCapabilitiesOwned> {
        Unimplemented.into()
    }

    fn spi_configure(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _config: ww_spi::SpiConfig,
    ) -> RpcResult<Result<ww_spi::SpiConfig, wire_weaver::Error<'_, ww_spi::SpiError>>> {
        Unimplemented.into()
    }

    fn spi_set_cs(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _active: bool,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ww_spi::SpiError>>> {
        Unimplemented.into()
    }

    fn spi_slave_capabilities(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
    ) -> RpcResult<ww_spi::SpiSlaveCapabilities> {
        Unimplemented.into()
    }

    fn spi_slave_frames(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _config: ww_spi::SpiSlaveConfig,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ww_spi::SpiError>>> {
        Unimplemented.into()
    }

    fn close_spi_slave_frames(&mut self, _cx: &mut Context<'_, impl BlockingEventOut>) {}

    fn stream_spi_slave_frames(&mut self) -> &mut ww_stream::tx::Counted {
        &mut self.spi_slave_frames_stream
    }

    fn spi_slave_map_write(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _offset: exact_units::Index<exact_units::units::Byte, u32, exact_units::Unbounded>,
        _data: wire_weaver::shrink_wrap::MaxLen<Vec<u8>, 512>,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ww_spi::SpiError>>> {
        Unimplemented.into()
    }

    fn spi_slave_map_read(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _offset: exact_units::Index<exact_units::units::Byte, u32, exact_units::Unbounded>,
        _len: exact_units::Fixed<
            exact_units::units::Byte,
            exact_units::prefix::One,
            u16,
            exact_units::Unbounded,
        >,
    ) -> RpcResult<
        Result<
            wire_weaver::shrink_wrap::MaxLen<Vec<u8>, 512>,
            wire_weaver::Error<'_, ww_spi::SpiError>,
        >,
    > {
        Unimplemented.into()
    }

    fn credit_spi_slave_answers(&mut self) -> &mut ww_stream::sink::SinkCredit {
        &mut self.spi_slave_answers_credit
    }

    fn sideband_spi_slave_answers(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _sideband: ww_client_server::StreamSideband,
    ) -> Option<ww_client_server::StreamSideband> {
        None
    }

    fn write_spi_slave_answers(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _data: &wire_weaver::shrink_wrap::tail_bytes::TailBytes<'_>,
    ) {
    }

    fn spi_slave_clear_answers(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
    ) -> RpcResult<
        exact_units::Fixed<
            exact_units::units::Item,
            exact_units::prefix::One,
            u32,
            exact_units::Unbounded,
        >,
    > {
        Unimplemented.into()
    }

    fn new_stream_session(&mut self) -> u32 {
        self.stream_sessions = self.stream_sessions.wrapping_add(1);
        self.stream_sessions
    }
}

// --8<-- [start:spi_codegen]
// an adapter without monitoring hardware
wire_weaver::ww_codegen!(book_api::SpiAdapter for Server, server = true, omit = ["spi.monitor"]);
// --8<-- [end:spi_codegen]
