//! What is stored survives a restart and another version of the API, and gives a level nothing that its API refuses.

use embassy_futures::block_on;
use embedded_storage_async::nor_flash::NorFlash;
use wire_weaver::lifecycle::{ArmTable, HoldRule, Level, LevelKey, Place};
use wire_weaver::prelude::*;
use wire_weaver::shrink_wrap::{ArrayVec, UNib32};
use ww_device::arming::Arms;
use ww_lifecycle::WithoutHost::{KeepGoing, Stop};
use ww_lifecycle::{ChoiceError, HoldTime, LevelChoices, PathId, StoreState, WithoutHost};
use ww_lifecycle_device::stored::{ARRAYS_MAX, CHOICES_MAX, LifecycleSettings, StoredChoice};
use ww_lifecycle_device::{ArmedLevels, SetError};
use ww_settings::dump::analyze;
use ww_settings::record::Record;
use ww_settings::{Debounce, Settings, Store};
use ww_si::{Fixed, Millis};

use crate::device_tests::{self, CHOICES, Flash, new_flash, store_of};
use crate::versions;

/// Places of every table here.
const PLACES: usize = 12;

/// Nothing is armed here: the levels come with `load`.
static NO_API: ArmTable = ArmTable {
    levels: &[],
    items: &[],
    version: Some(ww_arming::ARMING_FULL_GID.version),
};

/// A firmware of one version of the API, started on `flash`.
struct Firmware {
    held: ArmedLevels<PLACES>,
    store: Store<Flash, 256>,
}

/// What counts for one level: its path, the chosen time and whether it keeps going.
type InForce = (Vec<u32>, Option<u32>, bool);

impl Firmware {
    fn start(levels: &'static [Level], flash: Flash) -> Self {
        let arms: &'static Arms<PLACES> = Box::leak(Box::new(Arms::new(&NO_API)));
        let mut held = ArmedLevels::new(arms, CHOICES);
        let mut store = store_of(flash);
        block_on(held.load(levels, &mut store)).expect("the flash works");
        Self { held, store }
    }

    fn choose(
        &mut self,
        level: &[u32],
        time: Option<u32>,
        without_host: WithoutHost,
    ) -> Result<(), SetError> {
        let path: Vec<_> = level.iter().map(|id| PathId::new(UNib32(*id))).collect();
        let path = RefVec::Slice { slice: &path };
        let time = time.map(ms);
        block_on(
            self.held
                .set_level(&mut self.store, &path, time, without_host),
        )
    }

    fn state(&mut self) -> StoreState {
        shown(&mut self.held).stored
    }

    fn in_force(&mut self) -> Vec<InForce> {
        let levels = shown(&mut self.held).levels;
        let levels = levels.iter().map(|level| {
            let level = level.expect("a level");
            let path = level.level.iter().map(|id| id.expect("an id").get().0);
            (
                path.collect(),
                level.time.map(|time| time.get().0),
                level.without_host == WithoutHost::KeepGoing,
            )
        });
        levels.collect()
    }

    fn flash(mut self) -> Flash {
        self.store.flash().clone()
    }
}

fn shown<const P: usize>(held: &mut ArmedLevels<P>) -> LevelChoices<'_> {
    match held.levels() {
        GetResult::<_, CommonError>::Value(levels) => levels,
        _ => panic!("no room"),
    }
}

fn ms(ms: u32) -> HoldTime {
    HoldTime::new(UNib32(ms))
}

/// What `ww_lifecycle_device` 0.1.1 wrote for [`chosen`] on a device whose programs took holds. It never changes:
/// such devices are in use.
const STORED_WITH_HOLDS: &[u8] = &[
    0x57, 0x53, 0x01, 0xff, 0x01, 0x00, 0x00, 0x00, 0x8e, 0x52, 0xf3, 0x24, 0xff, 0xff, 0xff, 0xff,
    0x0e, 0x00, 0x02, 0xa5, 0x01, 0x00, 0x00, 0x00, 0xa3, 0x88, 0xf8, 0xc5, 0x01, 0x01, 0x10, 0x11,
    0x01, 0x8b, 0x51, 0xa9, 0xca, 0x00, 0x10, 0x11, 0x71, 0x09, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0x18, 0x00, 0x02, 0xa5, 0x02, 0x00, 0x00, 0x00, 0x8e, 0x6b, 0xa2, 0x3c, 0x01, 0x01, 0x10, 0x11,
    0x01, 0x8b, 0x51, 0xa9, 0xca, 0x00, 0x10, 0x11, 0x8b, 0x51, 0xa9, 0xca, 0x18, 0x8c, 0xe7, 0x00,
    0x11, 0x19, 0x72, 0x2a, 0xff, 0xff, 0xff, 0xff, 0x21, 0x00, 0x02, 0xa5, 0x03, 0x00, 0x00, 0x00,
    0x5b, 0x27, 0x0b, 0xd9, 0x01, 0x01, 0x10, 0x11, 0x01, 0x8b, 0x51, 0xa9, 0xca, 0x00, 0x10, 0x11,
    0x8b, 0x51, 0xa9, 0xca, 0x18, 0x8c, 0xe7, 0x00, 0x11, 0x5d, 0x4a, 0x64, 0xd8, 0x8c, 0xd4, 0x00,
    0x10, 0x09, 0x19, 0x73, 0x3b, 0xff, 0xff, 0xff,
];

/// Flash of a device that had holds, with [`STORED_WITH_HOLDS`].
pub fn chosen_with_holds() -> Flash {
    let mut image = new_flash().image().to_vec();
    image[..STORED_WITH_HOLDS.len()].copy_from_slice(STORED_WITH_HOLDS);
    Flash::from_image(device_tests::FLASH_BASE, &image)
}

/// Flash of the bench with a choice for each of its levels.
pub fn chosen() -> Flash {
    let mut bench = Firmware::start(device_tests::levels(), new_flash());
    bench.choose(&[1, 0], None, KeepGoing).unwrap();
    bench.choose(&[1, 1], Some(4000), Stop).unwrap();
    bench.choose(&[2], Some(300), Stop).unwrap();
    bench.flash()
}

#[test]
fn choices_are_there_after_a_restart() {
    let mut bench = Firmware::start(device_tests::levels(), chosen());
    assert_eq!(bench.state(), StoreState::Loaded);
    let expected = [
        (vec![1, 0], None, true),
        (vec![1, 1], Some(4000), false),
        (vec![2], Some(300), false),
    ];
    assert_eq!(bench.in_force(), expected);
}

/// The slots of the choices stored last on `flash`. The record also names the version of the crate that wrote it, which
/// is for people: no firmware refuses a record for it.
fn stored_slots(flash: &Flash) -> Vec<(u32, Vec<u8>)> {
    let image = flash.image().to_vec();
    let (word, page) = (
        <Flash as NorFlash>::WRITE_SIZE,
        <Flash as NorFlash>::ERASE_SIZE,
    );
    let dump = analyze(&image, device_tests::FLASH_BASE, word, page).expect("a store");
    let mut choices = dump.current.iter().filter(|record| record.key == CHOICES.0);
    let record = choices.next().expect("the choices");
    let record = Record::parse(record.bytes).expect("a record");
    let slots = record.blobs().map(|slot| slot.expect("a slot"));
    slots.map(|(slot, bytes)| (slot, bytes.to_vec())).collect()
}

/// A device that had holds keeps its choices, and its older firmware reads the ones made since.
#[test]
fn choices_are_stored_as_a_device_with_holds_stored_them() {
    let slots = stored_slots(&chosen());
    assert_ne!(slots, []);
    assert_eq!(slots, stored_slots(&chosen_with_holds()));
}

/// The fan is new, the motor and the supply changed their places and ids.
#[test]
fn a_version_with_one_more_level_in_another_order_finds_each_level_again() {
    let mut more = Firmware::start(versions::more(), chosen());
    let expected = [
        (vec![0], None, false),
        (vec![1], Some(300), false),
        (vec![2, 0], None, true),
        (vec![2, 1], Some(4000), false),
    ];
    let mut in_force = more.in_force();
    in_force.sort();
    assert_eq!(in_force, expected);
}

/// The motor is gone, the supply may not keep going any more and has a shorter limit.
#[test]
fn a_choice_that_is_no_longer_allowed_has_no_effect() {
    let mut strict = Firmware::start(versions::strict(), chosen());
    assert_eq!(strict.state(), StoreState::Loaded, "no error");
    let nothing = [(vec![0, 0], None, false), (vec![0, 1], None, false)];
    assert_eq!(strict.in_force(), nothing);
    // and a choice there leaves the ones without effect stored
    strict.choose(&[0, 1], Some(400), Stop).unwrap();
    let mut bench = Firmware::start(device_tests::levels(), strict.flash());
    let expected = [
        (vec![1, 0], None, true),
        (vec![1, 1], Some(400), false),
        (vec![2], Some(300), false),
    ];
    assert_eq!(bench.in_force(), expected);
}

/// The limit became 200 ms, but the level may keep going.
#[test]
fn a_time_over_a_later_limit_is_ignored_and_the_rest_counts() {
    let mut store = store_of(new_flash());
    let mut group = Settings::<LifecycleSettings, 144>::new(CHOICES, Debounce::default());
    block_on(group.load(&mut store)).unwrap();
    let motor = versions::short()[0].key.get();
    group.set(0, |stored| {
        let choice = StoredChoice {
            level: motor,
            element: ArrayVec::new(),
            time: Some(ms(300)),
            without_host: KeepGoing,
        };
        stored.levels.push(choice).unwrap();
    });
    block_on(group.persist(&mut store)).unwrap();
    let mut short = Firmware::start(versions::short(), store.into_flash());
    assert_eq!(short.in_force(), [(vec![0], None, true)]);
}

pub const fn level(key: u32, elements: u8, path: &'static [Option<u32>], first: u8) -> Level {
    Level {
        key: LevelKey::new(key),
        path,
        first: Place::new(first).expect("a place"),
        elements: Fixed::new(elements),
        hold: Some(HoldRule {
            required: false,
            keep_going: true,
            time: Millis::new(500),
            time_max: Millis::new(1000),
        }),
        limit: None,
    }
}

const WIDE: &[Level] = &[level(u32::MAX, 10, &[Some(0), None], 0)];
const NARROW: &[Level] = &[level(u32::MAX, 2, &[Some(0), None], 0)];

#[test]
fn an_element_beyond_a_shorter_array_has_no_effect() {
    let mut wide = Firmware::start(WIDE, new_flash());
    wide.choose(&[0, 1], None, KeepGoing).unwrap();
    wide.choose(&[0, 5], None, KeepGoing).unwrap();
    let mut narrow = Firmware::start(NARROW, wide.flash());
    let expected = [(vec![0, 0], None, false), (vec![0, 1], None, true)];
    assert_eq!(narrow.in_force(), expected);
}

#[test]
fn a_full_store_refuses_one_more_and_drops_only_what_is_gone() {
    let mut wide = Firmware::start(WIDE, new_flash());
    for element in 0..8 {
        wide.choose(&[0, element], Some(1000), KeepGoing).unwrap();
    }
    let full = wide.choose(&[0, 8], None, KeepGoing).unwrap_err();
    let wire_weaver::Error::Api(ChoiceError::Full { max }) = full else {
        panic!("{full:?}");
    };
    assert_eq!(max.get().0, CHOICES_MAX as u32);
    // the stored one of a level that is there can change, and back to the API's terms makes room
    wide.choose(&[0, 3], Some(700), Stop).unwrap();
    wide.choose(&[0, 4], None, Stop).unwrap();
    wide.choose(&[0, 8], None, KeepGoing).unwrap();
    // six of the eight are gone here: an old one makes room
    let mut narrow = Firmware::start(NARROW, wide.flash());
    narrow.choose(&[0, 1], None, Stop).unwrap();
    narrow.choose(&[0, 1], Some(20), Stop).unwrap();
    let expected = [
        (vec![0, 0], Some(1000), true),
        (vec![0, 1], Some(20), false),
    ];
    assert_eq!(narrow.in_force(), expected);
}

/// A later version that stores more choices.
#[derive(ww_settings::Settings, Clone, Debug, PartialEq)]
struct Larger {
    #[setting(slot = 0, default = ArrayVec::new())]
    levels: ArrayVec<StoredChoice, 12>,
}

fn entry(element: u32) -> StoredChoice {
    let mut indices = ArrayVec::<_, ARRAYS_MAX>::new();
    indices.push(PathId::new(UNib32(element))).unwrap();
    StoredChoice {
        level: u32::MAX,
        element: indices,
        time: None,
        without_host: KeepGoing,
    }
}

#[test]
fn a_version_that_stores_more_choices_reads_these() {
    let mut wide = Firmware::start(WIDE, new_flash());
    for element in 0..8 {
        wide.choose(&[0, element], None, KeepGoing).unwrap();
    }
    let mut store = store_of(wide.flash());
    let mut larger = Settings::<Larger, 256>::new(CHOICES, Debounce::default());
    let report = block_on(larger.load(&mut store)).unwrap();
    assert_eq!(report.stats.bad_fields, 0);
    let stored: Vec<_> = (0..8).map(entry).collect();
    assert_eq!(larger.get().levels.as_slice(), stored);
}

/// Back to this version with more than it can hold.
#[test]
fn a_store_that_cannot_be_read_stops_every_level_and_says_so() {
    let mut store = store_of(new_flash());
    let mut larger = Settings::<Larger, 256>::new(CHOICES, Debounce::default());
    block_on(larger.load(&mut store)).unwrap();
    larger.set(0, |stored| {
        for element in 0..9 {
            stored.levels.push(entry(element)).unwrap();
        }
    });
    block_on(larger.persist(&mut store)).unwrap();

    let mut wide = Firmware::start(WIDE, store.into_flash());
    assert_eq!(wide.state(), StoreState::Unreadable);
    assert!(wide.in_force().iter().all(|(_, _, keeps)| !keeps));
    let refused = wide.choose(&[0, 1], None, KeepGoing).unwrap_err();
    assert_eq!(
        refused,
        wire_weaver::Error::Api(ChoiceError::StoreUnreadable)
    );
    block_on(wide.held.reset_levels(&mut wide.store)).unwrap();
    assert_eq!(wide.state(), StoreState::Loaded);
    wide.choose(&[0, 1], None, KeepGoing).unwrap();
    let mut wide = Firmware::start(WIDE, wide.flash());
    assert!(wide.in_force()[1].2);
}

/// The flash loses power within the first word of the new choices.
#[test]
fn a_choice_that_is_not_stored_changes_nothing() {
    let mut bench = Firmware::start(device_tests::levels(), chosen());
    let before = bench.in_force();
    bench.store.flash().cut_after(1);
    let refused = bench.choose(&[2], Some(900), Stop).unwrap_err();
    let code = ww_lifecycle_device::FAULT_FLASH;
    assert_eq!(refused, CommonError::Fault { code }.into());
    assert_eq!(bench.in_force(), before);

    let mut flash = bench.flash();
    flash.power_on();
    let mut bench = Firmware::start(device_tests::levels(), flash);
    assert_eq!(bench.in_force(), before);
}

#[test]
fn before_the_store_is_read_nothing_is_changed() {
    let arms: &'static Arms<PLACES> = Box::leak(Box::new(Arms::new(&NO_API)));
    let mut held = ArmedLevels::<PLACES>::new(arms, CHOICES);
    let mut store = store_of(new_flash());
    let busy = block_on(held.set_level(&mut store, &RefVec::new(), None, KeepGoing));
    assert_eq!(busy, Err(CommonError::Busy.into()));
    assert_eq!(shown(&mut held).stored, StoreState::NotLoaded);
}

/// The longest path, numbers and name there are.
#[test]
fn the_longest_entry_fits() {
    const PATH: &[Option<u32>] = &[Some(u32::MAX); 8];
    const LONG: &[Level] = &[Level {
        hold: Some(HoldRule {
            required: false,
            keep_going: true,
            time: Millis::new(u32::MAX),
            time_max: Millis::new(u32::MAX),
        }),
        ..level(1, 1, PATH, 0)
    }];
    let arms: &'static Arms<1> = Box::leak(Box::new(Arms::new(&NO_API)));
    let mut held = ArmedLevels::<1>::new(arms, CHOICES);
    let mut store = store_of(new_flash());
    block_on(held.load(LONG, &mut store)).unwrap();
    let path = [PathId::new(UNib32(u32::MAX)); 8];
    let path = RefVec::Slice { slice: &path };
    block_on(held.set_level(&mut store, &path, Some(ms(u32::MAX)), KeepGoing)).unwrap();
    assert_eq!(shown(&mut held).levels.len(), 1);
}

/// Codegen refuses such a level. A choice that has no room for its indices is refused too, never dropped unsaid.
#[test]
fn a_level_under_more_arrays_than_are_stored_is_refused() {
    const PATH: &[Option<u32>] = &[Some(1), None, None, None];
    const DEEP: &[Level] = &[Level {
        hold: Some(HoldRule {
            required: false,
            keep_going: true,
            time: Millis::new(1000),
            time_max: Millis::new(2000),
        }),
        ..level(1, 1, PATH, 0)
    }];
    let mut firmware = Firmware::start(DEEP, new_flash());
    let refused = firmware.choose(&[1, 0, 0, 0], None, KeepGoing);
    assert_eq!(refused, Err(ChoiceError::NoSuchLevel.into()));
    assert_eq!(firmware.in_force(), [(vec![1, 0, 0, 0], None, false)]);
}
