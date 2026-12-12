/// The allowance as a `ww_settings` group in the board's settings store, under the key the image's [Locator] names
/// (`allowance_key`). All defaults: none.
#[derive(ww_settings::Settings, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct AllowanceGroup {
    /// [StoredAllowance::image]
    #[setting(slot = 0, default = 0)]
    pub image: u64,
    /// [StoredAllowance::reworks], bit n = rework n
    #[setting(slot = 1, default = 0)]
    pub reworks: u64,
}

impl From<AllowanceGroup> for StoredAllowance {
    fn from(g: AllowanceGroup) -> Self {
        StoredAllowance {
            image: g.image,
            reworks: ReworkSet(g.reworks),
        }
    }
}

impl From<StoredAllowance> for AllowanceGroup {
    fn from(a: StoredAllowance) -> Self {
        AllowanceGroup {
            image: a.image,
            reworks: a.reworks.0,
        }
    }
}

/// The board's bench record and the allowance, as the [Locator] finds them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct BenchRecord {
    /// The revision letter, `None` when the record doesn't set one (or there is no record).
    pub revision: Option<u8>,
    /// Reworks applied, empty without a record.
    pub reworks: ReworkSet,
    pub allowance: StoredAllowance,
}

impl BenchRecord {
    /// The revision as the image table writes it, `""` when not set.
    pub fn revision_str(&self) -> &str {
        match &self.revision {
            Some(r) => core::str::from_utf8(core::slice::from_ref(r)).unwrap_or(""),
            None => "",
        }
    }
}

/// Why the bench record couldn't be read. A firmware refuses to boot on it as on an unknown rework: it can't tell
/// what the board is.
#[derive(Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ReadError<E> {
    /// The locator's range doesn't fit the store (not whole pages of the flash's size, fewer than 2).
    Locator,
    /// The flash failed.
    Store(StoreError<E>),
    /// The record (or the allowance) is from a newer format, or doesn't decode.
    Unreadable,
}

impl<E> From<StoreError<E>> for ReadError<E> {
    fn from(e: StoreError<E>) -> Self {
        ReadError::Store(e)
    }
}

/// Most bytes of the bench record a reader looks at: it carries a revision and a set of reworks, a few bytes.
pub const MAX_RECORD: usize = 128;

/// Read the bench record and the allowance from `store` (over the range [Locator::store] of the board's flash).
/// No record: an empty one.
pub async fn read_bench<S: NorFlash, const B: usize, const K: usize>(
    store: &mut Store<S, B, K>,
    locator: &Locator,
) -> Result<BenchRecord, ReadError<S::Error>> {
    if !locator.has_record() {
        return Ok(BenchRecord::default());
    }
    let mut buf = [0u8; MAX_RECORD];
    let mut bench = BenchRecord::default();
    if let Some(len) = store.fetch(Key(locator.record_key), &mut buf).await? {
        let record = Record::parse(&buf[..len]).map_err(|_| ReadError::Unreadable)?;
        bench.revision = slot::<u8, _>(&record, locator.revision_slot)?.filter(|&r| r != 0);
        bench.reworks = ReworkSet(match locator.reworks_width {
            4 => slot::<u32, _>(&record, locator.reworks_slot)?.unwrap_or(0) as u64,
            _ => slot::<u64, _>(&record, locator.reworks_slot)?.unwrap_or(0),
        });
    }
    let mut allowance: Settings<AllowanceGroup, MAX_RECORD> =
        Settings::new(Key(locator.allowance_key), Debounce::default());
    let report = allowance.load(store).await.map_err(|e| match e {
        ww_settings::Error::Store(e) => ReadError::Store(e),
        _ => ReadError::Unreadable,
    })?;
    if report.unreadable.is_some() {
        return Err(ReadError::Unreadable);
    }
    bench.allowance = (*allowance.get()).into();
    Ok(bench)
}

fn slot<T: for<'a> ww_settings::shrink_wrap::DeserializeShrinkWrap<'a>, E>(
    record: &Record<'_>,
    slot: u8,
) -> Result<Option<T>, ReadError<E>> {
    match record.blob(slot as u32) {
        None => Ok(None),
        Some(bytes) => T::from_ww_bytes(bytes)
            .map(Some)
            .map_err(|_| ReadError::Unreadable),
    }
}

/// The boot check every guarding firmware runs first thing in `main`: read the bench record and the allowance from
/// `flash` (the board's flash, offsets as its driver counts: a `ww_settings::mapped::MappedFlash` before any
/// driver is up) where the image table's locator says, and [decide] for the board `name` with the image's own
/// [ImageId]. `Err` when the record can't be read: refuse as for [Guard::Refuse].
pub async fn boot_check<S: NorFlash>(
    table: &ImageTable<'_>,
    flash: S,
    name: &str,
    own: Option<ImageId>,
) -> Result<(Guard, BenchRecord), ReadError<S::Error>> {
    let locator = table.locator();
    if !locator.has_record() {
        return Ok((Guard::Run, BenchRecord::default()));
    }
    let mut store: Store<S, 64, 4> =
        Store::new(flash, locator.store()).map_err(|_| ReadError::Locator)?;
    let bench = read_bench(&mut store, &locator).await?;
    let known = table
        .known(name, bench.revision_str())
        .unwrap_or(ReworkSet::EMPTY);
    Ok((decide(known, bench.reworks, bench.allowance, own), bench))
}
