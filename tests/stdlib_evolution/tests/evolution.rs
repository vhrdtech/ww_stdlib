//! Every crate of this repository checked against its own `api_snapshots/` (the evolution checker of
//! `wire_weaver_evolution`), one test per crate, from this crate rather than each crate's own `tests/evolution.rs`
//! (TOOL-31): the `wire_weaver_evolution` dev-dependency turns on wide number features in shared deps (`ww_numeric`,
//! `exact_units`) through cargo's feature unification, which would break a narrow feature-set test of a crate that
//! took it itself. `WW_API_SAVE=1 cargo test -p stdlib_evolution --test evolution <crate>` saves that crate's
//! current version's snapshot (`ww api save <crate>` does the same). Consecutive saved versions of every crate are
//! checked too. The snapshots of the crates these depend on (`exact_units`, the base crates, the framework) are read
//! from their checkouts that `Cargo.lock` pins.

use std::path::{Path, PathBuf};
use wire_weaver_evolution::Check;
use ww_snapshots::Resolver;
use ww_snapshots::ww_self::definition_cache::{self, Kind};
use ww_snapshots::ww_self::left_out::LeftOutOwned;
use ww_snapshots::ww_self::signature::{
    Signatures, signatures_of, trait_signatures, type_signatures,
};
use ww_snapshots::ww_self::{ApiBundleOwned, ApiLevelLocationOwned, TypeLocationOwned, TypeOwned};
use ww_snapshots::ww_version::{FullVersionOwned, VersionOwned};

fn check(name: &str) {
    check_at(Path::new(name));
}

/// The crate at `path`, relative to the repository root.
fn check_at(path: &Path) {
    // `strict(true)` (TOOL-35): our own repo wants a reason on every `#[no_unit_hint]`, opted in explicitly
    // here rather than implied by `require_current` (external users copying the documented
    // `tests/evolution.rs` template, docs/evolution/checker_tool.md, aren't forced into writing one).
    Check::new(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path),
    )
    .require_current(true)
    .strict(true)
    .assert();
}

/// The repository root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The crates of this repository with `api_snapshots/`.
fn crate_dirs() -> Vec<PathBuf> {
    let mut crate_dirs: Vec<PathBuf> = std::fs::read_dir(root())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.join("Cargo.toml").exists() && path.join("api_snapshots").is_dir())
        .collect();
    crate_dirs.sort();
    crate_dirs
}

/// A resolver over [`crate_dirs`] and the checkouts `Cargo.lock` pins of the other crates with `api_snapshots/`
/// (`exact_units`, the base crates, the framework), whose snapshots these refer to, and nothing else: no cache, no
/// network.
fn resolver() -> Resolver {
    let mut sources = ww_snapshots::cargo::CargoSources::default();
    sources.entry_dir = Some(root());
    let root = root().canonicalize().unwrap();
    let dependencies: Vec<(String, PathBuf)> = sources
        .locked_package_dirs()
        .unwrap()
        .into_iter()
        .map(|(name, _, dir)| (name, dir))
        .filter(|(_, dir)| dir.join("api_snapshots").is_dir())
        .filter(|(_, dir)| !dir.canonicalize().is_ok_and(|dir| dir.starts_with(&root)))
        .collect();
    assert!(
        dependencies.iter().any(|(name, _)| name == "exact_units"),
        "exact_units is not in Cargo's sources"
    );
    let dependencies = dependencies.into_iter().map(|(_, dir)| dir);
    Resolver::new().with_crate_dirs(crate_dirs().into_iter().chain(dependencies))
}

/// Consecutive versions in each crate's `api_snapshots/` follow the rules: every crate of [`crate_dirs`], side by
/// side, as the work grows with every release. The definitions they refer to come from [`resolver`] alone: a search of
/// everything Cargo has on the machine takes longer the more is on it.
#[test]
fn saved_snapshots_evolve_correctly() {
    let resolver = &resolver();
    std::thread::scope(|s| {
        for crate_dir in crate_dirs() {
            s.spawn(move || snapshots_evolve_correctly(resolver, &crate_dir));
        }
    });
}

/// Consecutive versions in the `api_snapshots/` of the crate in `crate_dir` follow the rules.
fn snapshots_evolve_correctly(resolver: &Resolver, crate_dir: &Path) {
    let dir = ww_snapshots::Dir::of_crate(crate_dir);
    let mut snapshots: Vec<_> = dir
        .files()
        .unwrap()
        .into_iter()
        .map(|(version, path)| {
            let snapshot = wire_weaver_evolution::snapshot_files::read(&path).unwrap();
            (version, snapshot)
        })
        .collect();
    snapshots.sort_by_key(|(v, _)| (v.version.major.0, v.version.minor.0, v.version.patch.0));
    for pair in snapshots.windows(2) {
        let (old, new) = (&pair[0].1, &pair[1].1);
        let report = wire_weaver_evolution::compare_recorded(
            resolver,
            &old.bundle,
            &old.recorded,
            &new.bundle,
            &new.recorded,
            &[],
            &[],
        )
        .unwrap();
        report
            .check_version()
            .unwrap_or_else(|e| panic!("{}: {e}: {:?}", crate_dir.display(), report.breaking));
    }
}

#[test]
fn ww_adc() {
    check("ww_adc");
}

#[test]
fn ww_block() {
    check("ww_block");
}

#[test]
fn ww_board_info() {
    check("ww_board_info");
}

#[test]
fn ww_can_bus() {
    check("ww_can_bus");
}

#[test]
fn ww_counters() {
    check("ww_counters");
}

#[test]
fn ww_dfu() {
    check("ww_dfu");
}

#[test]
fn ww_firmware_info() {
    check("ww_firmware_info");
}

#[test]
fn ww_gpio() {
    check("ww_gpio");
}

#[test]
fn ww_gpio_hl() {
    check("ww_gpio_hl");
}

#[test]
fn ww_i2c() {
    check("ww_i2c");
}

#[test]
fn ww_i2c_hl() {
    check("ww_i2c_hl");
}

#[test]
fn ww_indication() {
    check("ww_indication");
}

#[test]
fn ww_interned() {
    check("ww_interned");
}

#[test]
fn ww_lifecycle() {
    check("ww_lifecycle");
}

#[test]
fn ww_lifecycle_device() {
    check("ww_lifecycle_device");
}

#[test]
fn ww_log() {
    check("ww_log");
}

#[test]
fn ww_logic_analyzer() {
    check("ww_logic_analyzer");
}

#[test]
fn ww_memory() {
    check("ww_memory");
}

#[test]
fn ww_onewire() {
    check("ww_onewire");
}

#[test]
fn ww_panel() {
    check("ww_panel");
}

#[test]
fn ww_pin_diag() {
    check("ww_pin_diag");
}

#[test]
fn ww_pixels() {
    check("ww_pixels");
}

#[test]
fn ww_pwm() {
    check("ww_pwm");
}

#[test]
fn ww_recorder() {
    check("ww_recorder");
}

#[test]
fn ww_rework_guard() {
    check("ww_rework_guard");
}

#[test]
fn ww_sd() {
    check("ww_sd");
}

#[test]
fn ww_signal_generator() {
    check("ww_signal_generator");
}

#[test]
fn ww_spi() {
    check("ww_spi");
}

#[test]
fn ww_uart() {
    check("ww_uart");
}

#[test]
fn ww_uid() {
    check("ww_uid");
}

#[test]
fn ww_user_info() {
    check("ww_user_info");
}

/// Every skipped trait and type in a saved snapshot is found in the snapshot of its crate, with the same signature.
/// The one gap: `shrink_wrap` has no snapshot and `TailBytes` no form in the model (INT-9), so `ww_client_server`'s
/// reference to it stays a reference.
#[test]
fn snapshots_can_be_inlined() {
    let resolver = resolver();
    for dir in resolver.dirs() {
        for (version, path) in dir.files().unwrap() {
            let mut bundle = ww_snapshots::file::read(&path).unwrap().bundle;
            let mut not_inlined = resolver.inline_skipped(&mut bundle).not_inlined;
            not_inlined.retain(|n| {
                !(n.name == "tail_bytes::TailBytes"
                    && n.crate_version
                        .as_ref()
                        .is_some_and(|v| v.crate_id == "shrink_wrap"))
            });
            assert!(
                not_inlined.is_empty(),
                "{}: {}",
                version.crate_id,
                not_inlined
                    .iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
}

/// Every superseded definition decodes, matches the signature in its name, is found by it, and is of a crate version
/// with a saved snapshot, which has another definition of it (or none) (EVO-68).
#[test]
fn superseded_definitions_load() {
    let resolver = resolver();
    for dir in resolver.dirs() {
        for path in dir.superseded_files().unwrap() {
            let file_name = path.file_name().unwrap().to_str().unwrap();
            let (bundle, kind, name, signature) = parse_superseded(&path);
            let version = bundle.crate_version(0).unwrap();
            assert_eq!(
                definition_cache::file_name(kind, version, &name, &signature),
                file_name
            );
            let found = resolver
                .superseded(kind, version, &name, &signature)
                .unwrap_or_else(|| panic!("{file_name}: not found by signature"));
            assert!(bytes(found) == bytes(&bundle), "{file_name}");
            let snapshot = resolver
                .snapshot(version)
                .unwrap_or_else(|| panic!("{file_name}: no snapshot of its version"));
            let resolve = |v: &FullVersionOwned| resolver.snapshot(v);
            let current = match kind {
                Kind::Trait => (0..snapshot.traits.len() as u32).find_map(|idx| {
                    match &snapshot.traits[idx as usize] {
                        ApiLevelLocationOwned::InLine { level, .. } if level.trait_name == name => {
                            known_signatures(trait_signatures(snapshot, idx, &resolve))
                        }
                        _ => None,
                    }
                }),
                Kind::Type => (0..snapshot.types.len() as u32).find_map(|idx| {
                    match &snapshot.types[idx as usize] {
                        TypeLocationOwned::InLine {
                            ty: TypeOwned::Struct(s),
                            ..
                        } if s.qualified_name() == name => {
                            known_signatures(type_signatures(snapshot, idx, &resolve))
                        }
                        TypeLocationOwned::InLine {
                            ty: TypeOwned::Enum(e),
                            ..
                        } if e.qualified_name() == name => {
                            known_signatures(type_signatures(snapshot, idx, &resolve))
                        }
                        _ => None,
                    }
                }),
            };
            assert!(
                current.is_none_or(|current| current.with_docs != signature),
                "{file_name}: the snapshot has it, it is not superseded"
            );
        }
    }
}

/// The signatures of a definition a snapshot has now, `None` for one that reaches `TailBytes`: it has no form in the
/// model (INT-9 of `wire_weaver`), so nothing but a walk of the source can calculate them.
fn known_signatures<E: std::fmt::Display>(signatures: Result<Signatures, E>) -> Option<Signatures> {
    match signatures {
        Ok(signatures) => Some(signatures),
        Err(e)
            if e.to_string()
                .contains("shrink_wrap::tail_bytes::TailBytes is needed") =>
        {
            None
        }
        Err(e) => panic!("{e}"),
    }
}

/// The `shrink_wrap` bytes of a bundle, to compare two.
fn bytes(bundle: &ApiBundleOwned) -> Vec<u8> {
    ww_snapshots::ww_self::snapshot::encode(bundle).unwrap()
}

/// The bundle, kind, name and signature (with docs) of the superseded definition file at `path`, from its bytes, with
/// what the record beside it puts back (EVO-111).
fn parse_superseded(path: &Path) -> (ApiBundleOwned, Kind, String, Vec<u8>) {
    let file_name = path.file_name().unwrap().to_str().unwrap();
    let bytes = std::fs::read(path).unwrap();
    let signature = signatures_of(&bytes).unwrap().with_docs;
    let kind = if file_name.contains("-trait-") {
        Kind::Trait
    } else {
        Kind::Type
    };
    let name = file_name
        .rsplit_once('-')
        .and_then(|(rest, _)| rest.split_once(&format!("-{}-", kind.name())))
        .map(|(_, name)| name.replace('.', "::"))
        .unwrap();
    let mut bundle = definition_cache::decode(kind, &name, &signature, &bytes).unwrap();
    if let Ok(record) = std::fs::read(definition_cache::left_out_path(path)) {
        let shape = signatures_of(&bytes).unwrap().shape;
        LeftOutOwned::from_bytes(&record)
            .and_then(|left_out| left_out.restore(&mut bundle, &shape))
            .unwrap_or_else(|e| panic!("{file_name}: {e:#}"));
    }
    (bundle, kind, name, signature)
}

/// Signatures saved before INT-13 stay known: a plain struct (`ww_date_time::DateTime`, as `ww_board_info` 0.1.0
/// refers to it). Deployed devices refer to this definition by signature. It changed since (EVO-22, EVO-58, ...):
/// since EVO-68 a refresh in place keeps the definition it replaces, which keeps a pinned signature known. The pin is
/// read from the file that holds it, `ww_board_info` 0.1.0's snapshot (EVO-70): no signature bytes are written here
/// by hand. The same check of a trait with a unit marker (`ww_timebase::Clock`) is `wire_weaver`'s.
#[test]
fn signatures_from_before_marker_definitions() {
    let resolver = resolver();
    let snapshot_of = |crate_id: &str| {
        resolver
            .snapshot(&FullVersionOwned::new(
                crate_id.to_owned(),
                VersionOwned::new(0, 1, 0),
            ))
            .unwrap_or_else(|| panic!("no snapshot of {crate_id} 0.1.0"))
    };
    let resolve = |v: &FullVersionOwned| resolver.snapshot(v);

    let date_time = snapshot_of("ww_date_time");
    let idx = date_time
        .types
        .iter()
        .position(|t| {
            matches!(t, TypeLocationOwned::InLine { ty: TypeOwned::Struct(s), .. } if s.ident == "DateTime")
        })
        .unwrap();
    let signature = type_signatures(date_time, idx as u32, &resolve).unwrap();
    let board_info = snapshot_of("ww_board_info");
    let pinned = board_info
        .types
        .iter()
        .find_map(|t| match t {
            TypeLocationOwned::SkippedFullVersion {
                type_name,
                signature,
                ..
            } if type_name == "DateTime" => Some(signature.clone()),
            _ => None,
        })
        .expect("ww_board_info 0.1.0 leaves DateTime out");
    stays_known(
        &resolver,
        Kind::Type,
        date_time,
        "DateTime",
        &signature,
        &pinned,
    );
}

/// The definition `pinned` names (a signature with docs, as every reference was before EVO-69) is the snapshot's own
/// (`signatures`), or one an in-place refresh of the snapshot replaced and kept (EVO-68): a device naming it is still
/// understood.
fn stays_known(
    resolver: &Resolver,
    kind: Kind,
    snapshot: &ApiBundleOwned,
    name: &str,
    signatures: &Signatures,
    pinned: &[u8],
) {
    let version = snapshot.crate_version(0).unwrap();
    assert!(
        signatures.matches(pinned).is_same_shape()
            || resolver.superseded(kind, version, name, pinned).is_some(),
        "{} {name}: {signatures:02x?}, and no superseded definition with {pinned:02x?}",
        kind.name()
    );
}
