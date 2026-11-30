---
level: advanced
---

# ww_sd

`ww_sd` (STD-40) gives a host raw access to an SD card. The host sees the card's state, its registers as the card sent them, and the init sequence with what each step answered. It can also send single raw commands and get their response, status bits and timing. The crate is for bring-up, card checks and odd cards. On the device it passes each [[request]] through to the SDMMC or SPI driver.

It is `no_std` by default and depends on `wire_weaver` and `ww_error`.

```toml
[dependencies]
ww_sd = "0.1"
```

Reading and writing data is the `BlockDevice` of [`ww_block`](ww_block.md), served for the same card. `ww_block` holds the write lease that the changing commands of `ww_sd` need.

```rust
#[ww_trait]
pub trait SdCard {
    #[effect(read)]
    fn capabilities() -> Capabilities;
    #[effect(read)]
    fn state() -> CardState;
    stream!(detect: bool);
    #[effect(read)]
    fn registers() -> Result<SdRegisters<'i>, SdError>;
    #[effect(edit)]
    fn reinit(lease: Lease, max_clock: Fixed<Hertz, Kilo, u32>, bus_width: BusWidth) -> Result<InitReport<'i>, SdError>;
    #[effect(persist, destructive)]
    fn command(lease: Option<Lease>, cmd: RawCommand<'i>) -> Result<RawResponse<'i>, SdError>;
}
```

`Lease` is the type of `ww_block`, the same lease that `BlockDevice::claim` hands out. `max_clock` is a typed number of `ww_si`, `Fixed<Hertz, Kilo, u32>`, with the same bytes as the plain `u32` of kHz that it replaces.

## State and registers

- `capabilities()`: the host controller's `Interface` (`Sd` or `Spi`), its widest bus, its highest clock, UHS at 1.8 V, and `unrestricted`. That flag says whether this build lets [restricted commands](#raw-commands) through.
- `state()`: a `CardState` with `present`, the capacity class, the bus after the last init, and `leased`. The capacity class is `Sdsc`, `Sdhc`, `Sdxc` or `Sduc`. The bus is a `BusState` with the width, the clock in kHz, the `SpeedMode`, and whether it runs at 1.8 V. The field `leased` says whether a lease of `ww_block` holds the card.
- `detect`: card inserted (`true`) or removed (`false`).
- `registers()`: `SdRegisters` with CID, CSD, OCR, RCA, SCR and SD Status (`ACMD13`) as raw bytes, MSB first, as the card sent them. The host decodes them, so the device keeps no parser for fields that it doesn't use itself. The device reads them at init and caches them, so the call is safe at any time. It answers `CommonError::WrongState` before the card is initialized.

## Init with a report

`reinit(lease, max_clock, bus_width)` runs the init sequence again: `CMD0`, `CMD8`, `ACMD41`, `CMD2`, `CMD3` and so on, then bus width and speed up to the limits given. It answers an `InitReport`. For each step the report holds:

* the command and its argument;
* the first 32 bits of its response, and its `Outcome`;
* how often the device sent it, since `ACMD41` polls while the card is busy;
* how long it took.

The report ends with the state the card reached and the total time. A card that doesn't come up is no error: the report says where it stopped. `reinit` needs the lease, since the card's user loses the card meanwhile.

## Raw commands

`command(lease, cmd)` sends one `RawCommand`, which holds:

* the index (0..=63) and the argument;
* whether it is an application command, which sends `CMD55` first;
* the `ResponseType` that the controller expects: `None`, `R1`, `R1b`, `R2`, `R3`, `R6` or `R7`;
* an optional `DataPhase`: `Read { block_len, blocks }` or `Write { block_len, data }`, at most `MAX_DATA` = 4096 bytes;
* an optional timeout.

The answer `RawResponse` has:

- `outcome`: `Ok`, `ResponseTimeout`, `ResponseCrc`, `DataTimeout`, `DataCrc`, `BusyTimeout` or `Other { code }`. What the card did is data, not a failure of the call, so the bytes and the timing come back on a failure too. R3 has no CRC, so a controller that checks it anyway reports `ResponseCrc` with good bytes.
- `response`: the response bytes, MSB first, without start bit, index and CRC. They are 4 bytes, or 16 for R2. SPI mode differs; see [below](#in-spi-mode).
- `status`: the card status bits of an R1 or R1b response as `CardStatus`. It has the bits as constants (`CardStatus::ILLEGAL_COMMAND`, ...), `current_state()` and `is_error()`.
- `data`: what the data phase read.
- `timing`: the microseconds from sending the command to the end of the response, of the data phase, and of busy. The timing is what makes raw commands worth having, for bring-up and for judging cards.

When the call itself fails, the device did not send the command. The errors are `NoCard`, `BadLease`, `Restricted` and `CommonError::InvalidArgument`. `CommonError::Unsupported` answers a command that the interface doesn't have, in SPI mode.

### In SPI mode

A card in SPI mode answers with responses of its own, based on R1, and some commands don't exist there. A device whose `capabilities().interface` is `Spi` fills the answer as follows, as the `sd_proto` engine of rePort does:

- `response`: the bytes as the card sent them, R1 first. That is 1 byte for R1 and R1b, and 2 for R2 (`CMD13` and `ACMD13`: R1 and the second status byte). It is 5 for R3 and R7: R1, then the OCR or the echo of `CMD8`.
- `status`: R1, and the second byte of R2, mapped onto the card status bits of the SD bus, for every response. The error bits are set where SPI mode has them. `CURRENT_STATE` is 0 (idle) while R1 says idle, and 4 (tran) otherwise.
- The response format comes from the device's command table. The host's `ResponseType` counts only for an index that the table doesn't know.
- `CMD9`, `CMD10`, `CMD6`, `CMD30`, `ACMD13`, `ACMD22` and `ACMD51` read their block (CSD, CID, the switch status, ...) into `data`, also with `DataPhase::None`, since the card sends it either way.
- Commands that only the SD bus has (`CMD2`, `CMD3`, `CMD7`, `CMD11`, `CMD15`, `CMD19`, `ACMD6`) answer `CommonError::Unsupported`. So does `reinit` with a 4-bit bus.
- `Outcome::Other { code }` has these codes:
    * 0x01-0x0f: a read answered with this data error token. Bit 0 is an error, bit 1 a CC error, bit 2 a failed card ECC, bit 3 out of range.
    * 0x10: the card refused written data with a write error.
    * 0x11: a byte that is no data response token.
    * 0x12: the bus driver failed.
- `registers().rca` is `Rca(0)`. An `InitStep`'s `response` holds the OCR (R3) or the echo of `CMD8` (R7) where the command has one. Otherwise it holds R1 in bits 7:0 and the second byte of R2 in bits 15:8.

### What a command needs

`ww_sd::access(index, arg, app)` sorts commands into three `Access` classes. `RawCommand::access()` and `RawCommandOwned::access()` give the same answer, so a host can tell before it sends:

| `Access` | Commands | Needs |
|---|---|---|
| `Free` | reads and status queries: `CMD9`, `CMD10`, `CMD13`, `CMD17`, `CMD18`, `CMD19`, `CMD30`, `CMD55`, `CMD6` in check mode, `CMD56` read, `ACMD13`, `ACMD22`, `ACMD51`, and `CMD58` and `CMD59` of SPI mode | nothing |
| `Lease` | everything else: writes, `CMD38` erase, `CMD6` switch (changes the speed under the driver), `CMD0`, bus width, ... | the current lease of `ww_block::BlockDevice::claim` |
| `Restricted` | `CMD42` (lock, unlock, passwords, force erase) and `CMD27` (program CSD, whose permanent write-protect bit can't be cleared) | refused: they can lock a card or damage it for good |

The rule is an allow-list: a command not known to only read needs the lease. A firmware built with the feature **`raw-sd-unrestricted`** of `ww_sd` lets restricted commands through with the lease. That is for bring-up builds only, and `Capabilities::unrestricted` says so. `ww_sd::check_access(&cmd, lease_ok)` is the whole rule for the device's `command` [[handler]].

```rust
fn sd_command(
    &mut self,
    _cx: &mut Context<'_, impl BlockingEventOut>,
    lease: Option<ww_block::Lease>,
    cmd: ww_sd::RawCommand<'_>,
) -> RpcResult<Result<ww_sd::RawResponse<'_>, ww_sd::SdError>> {
    let lease_ok = lease.is_some_and(|l| self.lease_ok(l));
    if let Err(e) = ww_sd::check_access(&cmd, lease_ok) {
        return Ready(Err(e));
    }
    // hand the command to the driver
}
```

The firmware decides per link who may call the lease commands at all, where it hands out the lease. `ww_block` then answers `claim` with `CommonError::Refused`; see [Who may write](ww_block.md#who-may-write). `ww_sd` has no access rules of its own.

## Errors

`SdError` nests `CommonError` first (see [ww_error](ww_error.md)), then `NoCard`, `BadLease` and `Restricted { index }`. `BadLease` means that the command changes the card and the call has no current lease. Each call lists the errors it returns (`#[errors]`).

## Serving it

`ww api scaffold <crate>` prints the [[server]] struct and every [[handler]] stub. The device needs a hook for raw commands in its SD driver. `tests/block_sd` serves a mock card through `SdCard` and `BlockDevice`, with one shared lease.
