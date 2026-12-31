//! [`PanelReader`]: walks the bytes of a panel where they lie, one entry at a time.

use crate::limits::DEPTH_MAX;
use crate::types::{
    Condition, Kind, Node, NodeIndex, PanelUnit, Position, UnitIndex, Use, UseIndex, UseKind,
    WORDS, WordsVersion,
};
use core::marker::PhantomData;
use ww_api::shrink_wrap::raw_unsized::RawUnsized;
use ww_api::shrink_wrap::{BufReader, DeserializeShrinkWrap, Error};

/// A panel in flash, read in place.
///
/// It borrows every text from the bytes and needs no heap. Each step of a walk reads one entry, so the stack it takes
/// does not grow with the panel. A field that a newer version appended to [`Panel`](crate::Panel) is skipped.
///
/// [`drawn`](Self::drawn) is the walk for firmware: it decodes only what is asked for. [`nodes`](Self::nodes) and
/// [`unit`](Self::unit) decode whole entries, for which a small stack may have no room.
///
/// A walk keeps the reader and the place it has reached on the stack, so both hold only where things are.
#[derive(Clone)]
pub struct PanelReader<'i> {
    bytes: &'i [u8],
    nodes: Items<'i, Node<'i>>,
    uses: Items<'i, Use<'i>>,
    units: Items<'i, PanelUnit<'i>>,
}

/// What a panel says about itself, before its nodes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PanelHead<'i> {
    /// The id of the panel.
    pub id: &'i str,
    /// Its title.
    pub title: &'i str,
    /// What it is for. May be empty.
    pub help: &'i str,
    /// The version of the words it is written in.
    pub words: WordsVersion,
}

impl<'i> PanelHead<'i> {
    fn read(rd: &mut BufReader<'i>) -> Result<Self, Error> {
        Ok(Self {
            id: rd.read()?,
            title: rd.read()?,
            help: rd.read()?,
            words: rd.read()?,
        })
    }
}

impl<'i> PanelReader<'i> {
    /// Reads the head of the panel in `bytes` and finds its lists. Their entries are decoded when they are walked.
    #[inline(never)]
    pub fn new(bytes: &'i [u8]) -> Result<Self, Error> {
        let mut rd = BufReader::new(bytes);
        PanelHead::read(&mut rd)?;
        Ok(Self {
            bytes,
            nodes: Items::skip_in(bytes, &mut rd)?,
            uses: Items::skip_in(bytes, &mut rd)?,
            units: Items::at(bytes, &mut rd)?,
        })
    }

    /// What the panel says about itself.
    pub fn head(&self) -> Result<PanelHead<'i>, Error> {
        PanelHead::read(&mut BufReader::new(self.bytes))
    }

    /// The nodes in drawing order, each decoded whole.
    #[must_use]
    pub fn nodes(&self) -> Items<'i, Node<'i>> {
        self.nodes.clone()
    }

    /// What the panel uses.
    #[must_use]
    pub fn uses(&self) -> Items<'i, Use<'i>> {
        self.uses.clone()
    }

    /// The units of its numbers, each decoded whole.
    #[must_use]
    pub fn units(&self) -> Items<'i, PanelUnit<'i>> {
        self.units.clone()
    }

    /// The entry with the number `index`, `None` past the end.
    #[inline(never)]
    pub fn used(&self, index: UseIndex) -> Result<Option<Use<'i>>, Error> {
        self.uses().pick(usize::from(index.get()))
    }

    /// What the entry with the number `index` is, without its id and its help. It takes less stack than
    /// [`used`](Self::used).
    pub fn used_kind(&self, index: UseIndex) -> Result<Option<UseKind<'i>>, Error> {
        let raw = self.stored_kind(index)?;
        raw.map(|raw| raw.decode()).transpose()
    }

    /// The kind of an entry as it is stored.
    #[inline(never)]
    fn stored_kind(&self, index: UseIndex) -> Result<Option<RawUnsized<'i>>, Error> {
        let Some(raw) = self.uses().pick_raw(usize::from(index.get()))? else {
            return Ok(None);
        };
        let mut rd = BufReader::new(raw.0);
        rd.read::<&str>()?;
        rd.read::<&str>()?;
        rd.read().map(Some)
    }

    /// The unit with the number `index`, `None` past the end. A display that shows numbers as they come needs only
    /// its [symbol](Self::symbol).
    pub fn unit(&self, index: UnitIndex) -> Result<Option<PanelUnit<'i>>, Error> {
        self.units().pick(usize::from(index.get()))
    }

    /// What is written after a number of the unit `index`, `None` past the end.
    #[inline(never)]
    pub fn symbol(&self, index: UnitIndex) -> Result<Option<&'i str>, Error> {
        let raw = self.units().pick_raw(usize::from(index.get()))?;
        raw.map(|raw| BufReader::new(raw.0).read()).transpose()
    }

    /// The nodes that `draws` takes, each with the nearest container above it that is drawn. A node is decoded only as
    /// far as it is looked at.
    pub fn drawn<F: Fn(&Kind<'i>) -> bool>(&self, draws: F) -> DrawnNodes<'i, F> {
        DrawnNodes {
            nodes: self.nodes(),
            next: 0,
            open: [Open::default(); DEPTH],
            depth: 0,
            draws,
        }
    }
}

/// A node whose first fields are read. The others are read when they are asked for.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct StoredNode<'i> {
    /// Permanent id, unique in the panel.
    pub id: &'i str,
    /// The container it stands in, `None` at the top.
    pub parent: Option<NodeIndex>,
    bytes: &'i [u8],
}

impl<'i> StoredNode<'i> {
    #[inline(never)]
    fn new(bytes: &'i [u8]) -> Result<Self, Error> {
        let mut rd = BufReader::new(bytes);
        Ok(Self {
            id: rd.read()?,
            parent: rd.read()?,
            bytes,
        })
    }

    /// The reader after the id, the parent and the first `texts` of the label and the help.
    #[inline(never)]
    fn after(&self, texts: u8) -> Result<BufReader<'i>, Error> {
        let mut rd = BufReader::new(self.bytes);
        rd.read::<&str>()?;
        rd.read::<Option<NodeIndex>>()?;
        for _ in 0..texts {
            rd.read::<&str>()?;
        }
        Ok(rd)
    }

    /// Its label, or the title of a section.
    #[inline(never)]
    pub fn label(&self) -> Result<&'i str, Error> {
        self.after(0)?.read()
    }

    /// Its tooltip, empty where the entry it uses has the text.
    #[inline(never)]
    pub fn help(&self) -> Result<&'i str, Error> {
        self.after(1)?.read()
    }

    /// The version of the words that a reader must know to show it right.
    #[inline(never)]
    pub fn needs(&self) -> Result<WordsVersion, Error> {
        self.after(2)?.read()
    }

    /// It is off while any of these holds.
    #[inline(never)]
    pub fn conditions(&self) -> Result<Items<'i, Condition<'i>>, Error> {
        let mut rd = self.after(2)?;
        rd.read::<WordsVersion>()?;
        Items::at(self.bytes, &mut rd)
    }

    /// Where it stands in a [grid](Kind::Grid) or a [free area](Kind::Free).
    pub fn position(&self) -> Result<Option<Position>, Error> {
        self.last_fields()?.0.map(|raw| raw.decode()).transpose()
    }

    /// What it is.
    pub fn kind(&self) -> Result<Kind<'i>, Error> {
        self.last_fields()?.1.decode()
    }

    /// The position and the kind as they are stored. It is done before one of them is decoded, so that both don't take
    /// stack at the same time.
    #[inline(never)]
    fn last_fields(&self) -> Result<(Option<RawUnsized<'i>>, RawUnsized<'i>), Error> {
        let mut rd = self.after(2)?;
        rd.read::<WordsVersion>()?;
        Items::<Condition<'i>>::skip_in(self.bytes, &mut rd)?;
        Ok((rd.read()?, rd.read()?))
    }

    /// The whole node, decoded.
    pub fn node(&self) -> Result<Node<'i>, Error> {
        RawUnsized(self.bytes).decode()
    }

    /// Whether this crate knows everything the node asks for, see [`Node::is_understood`]. A node that can't be read
    /// is not understood.
    #[must_use]
    #[inline(never)]
    pub fn is_understood(&self) -> bool {
        self.needs().is_ok_and(|needs| needs <= WORDS)
            && self.knows_kind()
            && self.knows_conditions()
    }

    // a function each: their decoded parts are not on the stack at the same time
    #[inline(never)]
    fn knows_kind(&self) -> bool {
        self.kind()
            .is_ok_and(|kind| !matches!(kind, Kind::Unknown(_)))
    }

    #[inline(never)]
    fn knows_conditions(&self) -> bool {
        self.conditions()
            .is_ok_and(|mut all| all.all(|c| c.is_ok_and(|c| c.is_understood())))
    }
}

/// A walk over one list of a panel. An entry that can't be read ends it with the error.
///
/// It is as small as it can be, because a walk on a microcontroller holds several: the entries lie at the front of
/// `rest` and their lengths at its back, half a byte each or more, as `shrink_wrap` writes them.
pub struct Items<'i, T> {
    rest: &'i [u8],
    left: usize,
    /// The lower half of the last byte of `rest` is the end of a length that was read.
    half: bool,
    item: PhantomData<fn() -> T>,
}

// not derived: a derive would ask for `T: Clone`
impl<T> Clone for Items<'_, T> {
    fn clone(&self) -> Self {
        Self {
            item: PhantomData,
            ..*self
        }
    }
}

impl<'i, T: DeserializeShrinkWrap<'i>> Items<'i, T> {
    /// The list whose length is next in `rd`, a reader of `base`. `rd` stops before the first entry.
    fn at(base: &'i [u8], rd: &mut BufReader<'i>) -> Result<Self, Error> {
        let left = rd.read_rev_len()?;
        let (rest, half) = remaining(base, rd);
        Ok(Self {
            rest,
            left,
            half,
            item: PhantomData,
        })
    }

    /// The list that is next in `rd`, which goes on after it.
    fn skip_in(base: &'i [u8], rd: &mut BufReader<'i>) -> Result<Self, Error> {
        let list = Self::at(base, rd)?;
        for _ in 0..list.left {
            rd.read::<RawUnsized<'i>>()?;
        }
        Ok(list)
    }

    /// How many entries are left, as the list says. Bytes from outside may say more than they hold.
    #[must_use]
    pub fn left(&self) -> usize {
        self.left
    }

    /// The next entry as it is stored, not decoded.
    pub(crate) fn next_raw(&mut self) -> Option<Result<RawUnsized<'i>, Error>> {
        self.left = self.left.checked_sub(1)?;
        let entry = cut(&mut self.rest, &mut self.half);
        if entry.is_err() {
            self.left = 0;
        }
        Some(entry)
    }

    /// The entry `at` places on, without decoding those before it.
    pub(crate) fn pick(self, at: usize) -> Result<Option<T>, Error> {
        self.pick_raw(at)?.map(|raw| raw.decode()).transpose()
    }

    /// The entry `at` places on as it is stored.
    fn pick_raw(mut self, at: usize) -> Result<Option<RawUnsized<'i>>, Error> {
        for _ in 0..at {
            match self.next_raw() {
                Some(raw) => raw?,
                None => return Ok(None),
            };
        }
        self.next_raw().transpose()
    }
}

/// What `rd` has left of `base` from the next whole byte on, and whether half of the last byte is read.
fn remaining<'i>(base: &'i [u8], rd: &BufReader<'i>) -> (&'i [u8], bool) {
    let Some(at) = rd.cursors_in(base) else {
        return (&[], false);
    };
    let (from, to) = (at.front_bit.div_ceil(8), at.back_nibble.div_ceil(2));
    let half = !at.back_nibble.is_multiple_of(2);
    // the front may share its last byte with a length: then nothing is left
    (base.get(from..to).unwrap_or_default(), half)
}

/// Cuts the next entry off a list.
#[inline(never)]
fn cut<'i>(rest: &mut &'i [u8], half: &mut bool) -> Result<RawUnsized<'i>, Error> {
    let mut rd = BufReader::new(rest);
    if *half {
        // a length ends with a half byte that says so: read again it is a length of one digit
        rd.read_rev_len()?;
    }
    let entry = rd.read()?;
    (*rest, *half) = remaining(rest, &rd);
    Ok(entry)
}

impl<'i, T: DeserializeShrinkWrap<'i>> Iterator for Items<'i, T> {
    type Item = Result<T, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let entry = self.next_raw()?.and_then(|raw| raw.decode());
        if entry.is_err() {
            self.left = 0;
        }
        Some(entry)
    }
}

/// The deepest level, as an array length.
const DEPTH: usize = DEPTH_MAX.get() as usize;

/// No node: a number that no node of a panel within the limits has. It is half the size of an `Option`.
const NONE: u16 = u16::MAX;

/// A node whose children may still come.
#[derive(Copy, Clone, Default)]
struct Open {
    /// Its number.
    node: u16,
    /// The nearest drawn container, itself included, or [`NONE`].
    drawn: u16,
}

/// A node to draw, and where.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Drawn<'i> {
    /// Its number.
    pub index: NodeIndex,
    /// The nearest container above it that is drawn too, `None` at the top.
    pub container: Option<NodeIndex>,
    /// The node.
    pub node: StoredNode<'i>,
}

/// The walk of [`PanelReader::drawn`].
pub struct DrawnNodes<'i, F> {
    nodes: Items<'i, Node<'i>>,
    next: u16,
    open: [Open; DEPTH],
    depth: u8,
    draws: F,
}

impl<'i, F: Fn(&Kind<'i>) -> bool> DrawnNodes<'i, F> {
    /// The nearest drawn container of a node below `parent`, or [`NONE`]. It closes the nodes that are not above it.
    fn container(&mut self, parent: Option<NodeIndex>) -> u16 {
        let parent = parent.map(NodeIndex::get);
        while let Some(at) = self.depth.checked_sub(1) {
            if let Some(top) = self.open.get(usize::from(at))
                && Some(top.node) == parent
            {
                return top.drawn;
            }
            self.depth = at;
        }
        NONE
    }

    /// Whether a node is drawn, and whether others stand in it.
    #[inline(never)]
    fn looks_at(&self, node: &StoredNode<'i>) -> Result<(bool, bool), Error> {
        let kind = node.kind()?;
        Ok(((self.draws)(&kind), kind.is_container()))
    }
}

impl<'i, F: Fn(&Kind<'i>) -> bool> Iterator for DrawnNodes<'i, F> {
    type Item = Result<Drawn<'i>, Error>;

    // out of line: what it needs for a moment is not on the stack while the caller draws the node
    #[inline(never)]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let index = self.next;
            self.next = index.saturating_add(1);
            let node = match self
                .nodes
                .next_raw()?
                .and_then(|raw| StoredNode::new(raw.0))
            {
                Ok(node) => node,
                Err(e) => return Some(Err(e)),
            };
            let container = self.container(node.parent);
            let (drawn, is_container) = match self.looks_at(&node) {
                Ok(looks) => looks,
                Err(e) => return Some(Err(e)),
            };
            if is_container && let Some(slot) = self.open.get_mut(usize::from(self.depth)) {
                *slot = Open {
                    node: index,
                    drawn: if drawn { index } else { container },
                };
                self.depth = self.depth.saturating_add(1);
            }
            if drawn {
                return Some(Ok(Drawn {
                    index: NodeIndex::new(index),
                    container: (container != NONE).then_some(NodeIndex::new(container)),
                    node,
                }));
            }
        }
    }
}
