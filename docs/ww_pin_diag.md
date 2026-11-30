---
level: basic
---

# ww_pin_diag

`ww_pin_diag` gives a test raw access to a board's digital points, for bring-up, verification and production tests.
Such a test finds shorts to GND, to the supply and between pins. It also finds external pull resistors, floating
pins, and the pins that follow an expander output. It is one generic trait, so one host tool tests any board that implements it.

```rust
#[ww_trait]
pub trait PinDiag {
    const POINTS: RefVec<'i, Point<'i>>;
    #[effect(actuate)]
    fn set(point: Index<TestPoint, u16>, state: PointState) -> Result<(), PinDiagError<'i>>;
    #[effect(read)]
    fn read(point: Index<TestPoint, u16>) -> Result<Level, PinDiagError<'i>>;
    #[effect(actuate)]
    fn release_all();
}

pub enum PointState {
    Input { pull: Pull },
    Output { level: Level, drive: Drive }, // Drive::Normal or Drive::Weak
}
```

## Points

A *point* is a digital line the firmware lets a test touch: an MCU pin, a shift register output or an I/O
expander's pin. `POINTS` lists them, each with a `name`, a `group` and `caps`. A name comes from the schematic
(`"GPIO2"`, `"EX13"`), and a group gathers points (`"mcu"`, `"chain"`). The caps say whether the point can be
read, pulled up or down, or drive low or high, and whether it has a weaker drive.

A point's index in the list is its id in `set` and `read`, an `Index<TestPoint, u16>`. `TestPoint` is a counted
[[unit marker]] of this crate. It is not named `Point`, because `Point` is the struct above that describes one entry of
`POINTS`. `POINTS` is a [`const` item](../api/properties.md#const-items). A [[server]] built from a table provides it as
a `fn`: `const_model = "POINTS=fn"`, with `fn pins_points(&self)` for `pins: PinDiag`.

`set` takes a point away from its normal function until `release_all`. `release_all` gives every point back and
returns the board to the firmware's safe state. `read` gives the level on the pad, also while the point drives: a
point driving high that reads low is shorted to something stronger. A host sets and reads one point per call. The
[[framer]] packs many small calls into one [[frame]], so there are no multi-point [[methods]].

## Safety stays in the firmware

How a point is made, and what is safe to do with it, is the firmware's knowledge. A shift register output is a point
like any other. The host asks for a level, and the firmware checks its board's rules and shifts the chain, or
refuses.
The trait carries only the outcome:

| Error | When |
|---|---|
| `NoSuchPoint` | no point with that id |
| `NotCapable` | the point can never do this (see its caps): reading a shift register output, driving an input-only pin |
| `CommonError::InUse` | a function holds the point now |
| `Refused { rule }` | the board's rules forbid it in the current state of the other points: "two VREF sources" |

A change of several points is several `set`s, each checked on its own. A host orders them so that each step is safe,
turning a source off before turning another on. The firmware refuses a step through an unsafe state and never does
it.

Drive strength and slew rate are the firmware's choice. `Drive::Weak` asks for the weakest drive the point has. A
short-to-GND test drives high weakly and reads back, so a dead short wins and an external pull-down doesn't.

## Names as interned strings

Names and refusal rules are [`ww_interned::Interned`](#ww_interned). Such a value is either an index into the
firmware's string table (`Id`), which the host resolves from the firmware's ELF, or the text itself (`Text`). A device
without a table sends the text. A
host that can't resolve an id shows `#17`.

## ww_interned

```rust
pub enum Interned<'i> {
    Id(Index<InternedStr, UNib32>),  // index into the firmware's string table
    Text(&'i str),                   // the text itself
}
```

Text costs flash and bytes on the wire; an id costs a byte or two. The text lives only in the firmware's ELF. A host
finds the ELF by the device's [[build id]], as `ww counters` and `ww report` do.

On embedded targets the plan is defmt's own table. `defmt::intern!` already places strings in the ELF's `.defmt`
section, and upstream defmt has a proposal for an accessor of a `defmt::Str`'s index. Until then a device sends
`Text`.

## What a host does with it

- **Pulls**: reading with the internal pull-up, then the pull-down, tells an external pull-up, an external pull-down
  and a floating pin apart. Before each read the host drives the opposite level, so input latches such as RP2350-E9
  can't hold a stale level.
- **Shorts to GND / supply**: drive high weakly and read back (low: shorted to GND), drive low and read back (high:
  shorted to the supply).
- **Shorts between points**: the host drives each point alone, low with the others pulled up, then high with the
  others pulled down. The points that follow are shorted to it.
- **Connectivity**: drive an expander output and see which MCU pins follow.

The test pair `tests/pin_diag` runs these against a mock board. The board has a shorted pair, an external pull-up,
an input-only pin, two interlocked shift register outputs and a pin held by a function.

## `ww pins`: the tests on any device

`ww pins test` does all of the above on any device serving `PinDiag`. It finds the trait through the device's
[[introspection]] data, wherever the API has it. A board therefore needs no test code of its own on the host:

```
$ ww pins list
$ ww pins test GPIO0,GPIO5,P8,GPIO2..=GPIO7,'chain.*'
$ ww pins test --plan b200a.toml
$ ww pins test GPIO0..=GPIO9 --save b200a.toml
```

`ww pins test` tests each point only with what its caps allow. What it can't check shows as *not checked*, and a
refusal shows as *refused* with the device's reason. Neither stops the run. `release_all` ends every run, also on
Ctrl-C and errors.

A plan file adds expectations per point (`expect = "pull_up"`), narrower `allow` lists, and the points that are one
net on the board. `--save` writes what a good board shows into it. [`ww pins`](cli_pins.md) describes the options,
the selection syntax and the plan format.

The tests are a library, `ww_pin_probe`, so a test bench uses them without the CLI:

- `probe::run` runs them over anything implementing its `Pins` trait: `device::DevicePins` for a connected device,
  `mock::MockBoard` for tests;
- `select::select` picks the point list;
- `plan::Plan` and `plan::save` hold and write plan files.
