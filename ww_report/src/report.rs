//! `ww report`: [`DeviceInfo`] plus counters, the stored log and the last reset decoded with the firmware's ELF, in
//! one text a tester sends along with a bug report.

use crate::clients::Contract;
use crate::counters::{self, CountersReport};
use crate::crash::{CrashAddresses, CrashFrames, Symbolizer};
use crate::info::{
    Board, DeviceInfo, Firmware, Label, LastReset, Part, Rework, UnitId, collect_info,
};
use crate::log::{self, LogReport};
use defmt_decoder::Table;
use serde::Serialize;
use std::fmt::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How to find the ELF and what to put in the report.
#[derive(Default, Clone)]
pub struct ReportOptions {
    /// The ELF to use for everything. By default each build id the device reports is looked up (`target/`,
    /// `WW_ELF_PATH`, the ELF directory `ww elf add` fills).
    pub elf: Option<PathBuf>,
    /// Use an ELF although its build id differs from the device's
    pub force: bool,
    /// `defmt` table to decode the log with, instead of the one in the ELF
    pub defmt_table: Option<Arc<Table>>,
    /// Tool name and version, printed in the header
    pub tool: String,
}

/// A part of the report that needed an ELF, and which one it used.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Elf {
    pub path: String,
    pub build_id: String,
}

/// Everything `ww report` collects.
#[derive(Debug, Serialize)]
pub struct Report {
    pub tool: String,
    pub info: DeviceInfo,
    /// The last reset's call chain, decoded with the ELF of the firmware that crashed (CLT-59)
    pub crash: Part<CrashFrames>,
    pub counters: Part<CountersReport>,
    pub log: Part<LogReport>,
    /// Things worth knowing: an ELF that could not be checked, one that was not found
    pub notes: Vec<String>,
}

/// Collect the report. Each part that fails says why and the rest is still there.
pub async fn collect_report(contract: &Contract, options: &ReportOptions) -> Report {
    let info = collect_info(contract).await;
    let mut notes = vec![];
    let fw_id = info
        .firmware
        .value()
        .map(|f| f.build_id.clone())
        .unwrap_or_default();

    let crash = match info.last_reset.value() {
        Some(reset) => crash_frames(reset, &fw_id, options, &mut notes),
        None => Part::NotImplemented,
    };

    let counters = match counters::read_info(&contract.counters).await {
        Part::Value(counters_info) => {
            let id = counters_info.build_id.as_slice().to_vec();
            match resolve(options, &id, "counters", &mut notes) {
                Ok(elf) => match counters::read(&contract.counters, counters_info, &elf).await {
                    Ok(c) => Part::Value(c),
                    Err(e) => Part::Error(format!("{e:#}")),
                },
                Err(e) => Part::Error(e),
            }
        }
        Part::NotImplemented => Part::NotImplemented,
        Part::Error(e) => Part::Error(e),
    };

    let log = log_part(contract, options, &mut notes).await;

    Report {
        tool: options.tool.clone(),
        info,
        crash,
        counters,
        log,
        notes,
    }
}

/// The ELF for build id `id` (an empty one: only an explicit `--elf` is used), pushing what is worth knowing to
/// `notes`.
fn resolve(
    options: &ReportOptions,
    id: &[u8],
    what: &str,
    notes: &mut Vec<String>,
) -> Result<PathBuf, String> {
    if id.is_empty() && options.elf.is_none() {
        return Err(format!(
            "the device reports no build id for its {what}, so its ELF can't be found: pass --elf"
        ));
    }
    match cnt_core::elf::resolve(options.elf.as_deref(), Some(id), options.force) {
        Ok(resolved) => {
            if let Some(w) = resolved.warning
                && !notes.contains(&w)
            {
                notes.push(w);
            }
            Ok(resolved.path)
        }
        Err(e) => Err(format!("{e:#}")),
    }
}

fn crash_frames(
    reset: &LastReset,
    fw_id: &str,
    options: &ReportOptions,
    notes: &mut Vec<String>,
) -> Part<CrashFrames> {
    let addresses = CrashAddresses::from_last_reset(reset);
    if addresses.is_empty() {
        return Part::NotImplemented;
    }
    // the record names the firmware that crashed, which may be older than the one running now
    let id_hex = if reset.build_id.is_empty() {
        fw_id
    } else {
        &reset.build_id
    };
    let id: Vec<u8> = (0..id_hex.len() / 2)
        .filter_map(|i| u8::from_str_radix(&id_hex[2 * i..2 * i + 2], 16).ok())
        .collect();
    match resolve(options, &id, "crash record", notes) {
        Ok(path) => match Symbolizer::load(&path) {
            Ok(symbolizer) => Part::Value(symbolizer.symbolize(&addresses)),
            Err(e) => Part::Error(format!("{e:#}")),
        },
        Err(e) => Part::Error(e),
    }
}

async fn log_part(
    contract: &Contract,
    options: &ReportOptions,
    notes: &mut Vec<String>,
) -> Part<LogReport> {
    let info = match Part::from_result(contract.defmt.read_DEFMT().read().await) {
        Part::Value(i) => i,
        Part::NotImplemented => return Part::NotImplemented,
        Part::Error(e) => return Part::Error(e),
    };
    let table = if let Some(t) = &options.defmt_table {
        t.clone()
    } else {
        let path = match resolve(options, info.build_id.as_slice(), "log", notes) {
            Ok(p) => p,
            Err(e) => return Part::Error(e),
        };
        match load_table(&path) {
            Ok(t) => Arc::new(t),
            Err(e) => return Part::Error(e),
        }
    };
    if !contract.defmt_absolute {
        return Part::Error(
            "the stored log is a stream, which is opened on the device's own API path: connect without \
             traits-only so its introspection data is read".to_owned(),
        );
    }
    match log::read(&contract.defmt, &table).await {
        Ok(l) => Part::Value(l),
        Err(e) => Part::Error(format!("{e:#}")),
    }
}

fn load_table(path: &Path) -> Result<Table, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    match Table::parse(&bytes) {
        Ok(Some(t)) => Ok(t),
        Ok(None) => Err(format!("{} has no defmt table", path.display())),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

const STRING_WRITE: &str = "writing to a String cannot fail";

fn part<T>(
    out: &mut String,
    part: &Part<T>,
    show: impl FnOnce(&mut String, &T) -> fmt::Result,
) -> fmt::Result {
    match part {
        Part::Value(v) => show(out, v),
        Part::NotImplemented => {
            out.push_str("not implemented by this device\n");
            Ok(())
        }
        Part::Error(e) => writeln!(out, "unavailable: {e}"),
    }
}

/// `ww info` as text: the link facts (API, hello generations), then [`render_contract`].
#[expect(clippy::missing_panics_doc, reason = "writing to a String cannot fail")]
pub fn render_info(info: &DeviceInfo) -> String {
    let mut out = String::new();
    write_info(&mut out, info).expect(STRING_WRITE);
    out
}

fn write_info(out: &mut String, info: &DeviceInfo) -> fmt::Result {
    if let Some(api) = &info.api {
        match &info.api_wire {
            Some(wire) => {
                writeln!(out, "API        {api} (wire {wire})")?;
            }
            None => {
                writeln!(out, "API        {api}")?;
            }
        }
    }
    if let Some(generations) = &info.generations {
        writeln!(out, "Hello      {generations}")?;
    }
    write_contract(out, info)
}

/// What the device says about itself through the device contract traits, as text: firmware, board, ids, label and
/// last reset. `ww info` prints it after the link facts the command line prints itself.
#[expect(clippy::missing_panics_doc, reason = "writing to a String cannot fail")]
pub fn render_contract(info: &DeviceInfo) -> String {
    let mut out = String::new();
    write_contract(&mut out, info).expect(STRING_WRITE);
    out
}

fn write_contract(out: &mut String, info: &DeviceInfo) -> fmt::Result {
    write_firmware(out, &info.firmware)?;
    write_board(out, &info.board)?;
    write_ids(out, &info.ids)?;
    write_label(out, &info.label)?;
    write_last_reset(out, &info.last_reset)
}

fn write_firmware(out: &mut String, firmware: &Part<Firmware>) -> fmt::Result {
    if let Part::Value(f) = firmware {
        write!(out, "Firmware   {} {}", f.name, f.version)?;
        if let Some(git) = &f.git {
            write!(out, " ({git}")?;
            if let Some(built) = &f.built {
                write!(out, ", built {built}")?;
            }
            out.push(')');
        } else if let Some(built) = &f.built {
            write!(out, " (built {built})")?;
        }
        writeln!(out, ", {}", f.profile)?;
        let id = if f.build_id.is_empty() {
            "none (the firmware keeps no build id note)"
        } else {
            &f.build_id
        };
        writeln!(out, "Build id   {id}")?;
    } else {
        out.push_str("Firmware   ");
        part(out, firmware, |_, _| Ok(()))?;
    }
    Ok(())
}

fn write_board(out: &mut String, board: &Part<Board>) -> fmt::Result {
    out.push_str("Board      ");
    part(out, board, |o, b| {
        write!(o, "{} rev {} ({})", b.name, b.revision, b.revision_source)?;
        for (label, v) in [("variant", &b.variant), ("BOM", &b.bom_variant)] {
            if !v.is_empty() {
                write!(o, ", {label} {v}")?;
            }
        }
        if !b.serial.is_empty() {
            write!(o, ", serial {}", b.serial)?;
        }
        if let Some(d) = &b.build_date {
            write!(o, ", built {d}")?;
        }
        o.push('\n');
        write_reworks(o, &b.reworks)
    })
}

/// The rework lines; a device that doesn't keep the list says nothing.
fn write_reworks(out: &mut String, reworks: &Part<Vec<Rework>>) -> fmt::Result {
    match reworks {
        Part::Value(list) if list.is_empty() => out.push_str("Reworks    none\n"),
        Part::Value(list) => {
            for (i, r) in list.iter().enumerate() {
                let label = if i == 0 { "Reworks    " } else { "           " };
                let state = if r.applied { "applied" } else { "not applied" };
                match &r.title {
                    Some(title) => writeln!(out, "{label}rework {}: {title} ({state})", r.id),
                    None => writeln!(
                        out,
                        "{label}rework {} (unknown to this firmware): {state}, allowed for this image",
                        r.id
                    ),
                }?;
            }
        }
        Part::NotImplemented => {}
        Part::Error(e) => writeln!(out, "Reworks    unavailable: {e}")?,
    }
    Ok(())
}

fn write_ids(out: &mut String, ids: &Part<Vec<UnitId>>) -> fmt::Result {
    match ids {
        Part::Value(list) if list.is_empty() => out.push_str("Ids        none\n"),
        Part::Value(list) => {
            for (i, id) in list.iter().enumerate() {
                let label = if i == 0 { "Ids        " } else { "           " };
                let primary = if i == 0 { ", primary" } else { "" };
                writeln!(
                    out,
                    "{label}{} {} ({}{primary})",
                    id.kind, id.value, id.source
                )?;
            }
        }
        other => {
            out.push_str("Ids        ");
            part(out, other, |_, _| Ok(()))?;
        }
    }
    Ok(())
}

fn write_label(out: &mut String, label: &Part<Label>) -> fmt::Result {
    out.push_str("Label      ");
    part(out, label, |o, l| {
        write!(o, "{:?}", l.name)?;
        if let Part::Value(n) = &l.notes
            && !n.is_empty()
        {
            write!(o, ", notes {n:?}")?;
        }
        o.push_str(if l.persistent {
            " (kept over power cycles)\n"
        } else {
            " (lost at power off)\n"
        });
        Ok(())
    })
}

fn write_last_reset(out: &mut String, last_reset: &Part<LastReset>) -> fmt::Result {
    out.push_str("Last reset ");
    part(out, last_reset, |o, r| {
        write!(o, "{}", r.cause)?;
        if let Part::Value(n) = &r.boot_count {
            write!(o, ", boot {n} since cleared")?;
        }
        if r.boots_since_crash > 0 {
            write!(o, ", crash data {} boots old", r.boots_since_crash)?;
        }
        if let Some(up) = r.uptime {
            write!(o, ", ran {:.1} s", up.as_secs_f64())?;
        }
        o.push('\n');
        if !r.message.is_empty() {
            writeln!(o, "            message: {}", r.message)?;
        }
        if let Some(f) = &r.fault {
            writeln!(o, "            {f}")?;
        }
        Ok(())
    })
}

/// The report as one text file.
#[expect(clippy::missing_panics_doc, reason = "writing to a String cannot fail")]
pub fn render_report(report: &Report) -> String {
    let mut out = String::new();
    write_report(&mut out, report).expect(STRING_WRITE);
    out
}

fn write_report(out: &mut String, report: &Report) -> fmt::Result {
    writeln!(out, "# Device report ({})\n", report.tool)?;
    writeln!(
        out,
        "## Device\n\n```text\n{}```\n",
        render_info(&report.info)
    )?;
    for note in &report.notes {
        writeln!(out, "Note: {note}\n")?;
    }

    write_reset_section(out, report)?;
    write_counters_section(out, &report.counters)?;
    write_log_section(out, &report.log)
}

/// The last reset with the crash it left, its frames named where the ELF allowed.
fn write_reset_section(out: &mut String, report: &Report) -> fmt::Result {
    out.push_str("## Last reset\n\n");
    match &report.info.last_reset {
        Part::Value(r) => {
            writeln!(out, "Cause: {}", r.cause)?;
            if !r.build_id.is_empty() {
                writeln!(
                    out,
                    "Firmware that was running: build id {}",
                    hex_or(&r.build_id)
                )?;
            }
            if let Part::Value(n) = &r.boot_count {
                writeln!(out, "Boots since cleared: {n}")?;
            }
            writeln!(out, "Boots since the crash: {}", r.boots_since_crash)?;
            if !r.message.is_empty() {
                writeln!(out, "Message: {}", r.message)?;
            }
            write_crash(out, &report.crash, &r.stack)?;
        }
        other => part(out, other, |_, _| Ok(()))?,
    }
    Ok(())
}

/// The crash's call chain, or its stack words when they could not be named.
fn write_crash(out: &mut String, crash: &Part<CrashFrames>, stack: &[u32]) -> fmt::Result {
    match crash {
        Part::Value(frames) => {
            if let Some(summary) = frames.summary() {
                writeln!(out, "{summary}")?;
            }
            out.push_str("\n```text\n");
            out.push_str(&frames.render());
            out.push_str("```\n");
        }
        Part::Error(e) => {
            writeln!(out, "\nAddresses not named: {e}")?;
            if !stack.is_empty() {
                writeln!(out, "Stack: {}", words(stack))?;
            }
        }
        Part::NotImplemented => {}
    }
    Ok(())
}

fn write_counters_section(out: &mut String, counters: &Part<CountersReport>) -> fmt::Result {
    out.push_str("\n## Counters\n\n");
    part(out, counters, |o, c| {
        writeln!(o, "Decoded with {}\n\n```text", c.elf)?;
        let width = c.counters.iter().map(|c| c.name.len()).max().unwrap_or(0);
        for v in &c.counters {
            let unit = if v.unit.is_empty() {
                String::new()
            } else {
                format!(" {}", v.unit)
            };
            writeln!(
                o,
                "{} {:7} {:width$} {}{unit}",
                v.buffer, v.severity, v.name, v.value
            )?;
        }
        o.push_str("```\n");
        Ok(())
    })
}

fn write_log_section(out: &mut String, log: &Part<LogReport>) -> fmt::Result {
    out.push_str("\n## Log\n\n");
    part(out, log, |o, l| {
        if l.lines.is_empty() {
            o.push_str("The device's log is empty.\n");
        } else {
            o.push_str("```text\n");
            for line in &l.lines {
                writeln!(o, "{line}")?;
            }
            o.push_str("```\n");
        }
        Ok(())
    })
}

fn hex_or(id_hex: &str) -> &str {
    if id_hex.is_empty() { "unknown" } else { id_hex }
}

fn words(w: &[u32]) -> String {
    w.iter()
        .map(|w| format!("{w:#010x}"))
        .collect::<Vec<_>>()
        .join(" ")
}
