//! The list's rows in the runs a screen shows them in: the pages' own rows
//! first, then each group's, a heading with its group's first run. The
//! runs are kept in memory as the rows are read; the rows are not.

use core::ops::Range;

use super::{Feed, PARTS_MAX, Row, RowKind};

/// A run of rows, as kept: rows `start..end`, the first the heading when
/// it has one.
#[derive(Clone, Copy, Debug)]
pub(super) struct Kept {
    group: u8,
    heading: bool,
    publications: bool,
    start: u16,
    end: u16,
}

impl Feed {
    /// The rows in the parts a screen shows them in: the pages' own rows
    /// first (a feed may list its publications after its groups), then
    /// each group in order. A part is a run of one group's rows of one sort
    /// (links, or publications), the group's heading with its first run.
    pub fn parts(&self) -> Parts<'_> {
        Parts {
            kept: &self.parts,
            at: 0,
            groups: false,
        }
    }

    /// Row `index`, `row`, joins the run it goes on, or starts one: false
    /// when that would pass [`PARTS_MAX`].
    pub(super) fn part(&mut self, index: usize, row: &Row) -> bool {
        let publications = row.kind == RowKind::Publication;
        let at = u16::try_from(index).unwrap_or(u16::MAX);
        if let Some(last) = self.parts.last_mut()
            && row.kind != RowKind::Heading
            && last.group == row.group
            && last.end == at
        {
            let empty = last.end == last.start + u16::from(last.heading);
            if empty || last.publications == publications {
                last.publications = publications;
                last.end += 1;
                return true;
            }
        }
        if self.parts.len() >= PARTS_MAX {
            return false;
        }
        self.parts.push(Kept {
            group: row.group,
            heading: row.kind == RowKind::Heading,
            publications,
            start: at,
            end: at + 1,
        });
        true
    }
}

impl Kept {
    /// As two words, for [`Feed::keep`]: start and end; group, heading
    /// and publications.
    pub(super) fn words(self) -> [u32; 2] {
        [
            u32::from(self.start) | u32::from(self.end) << 16,
            u32::from(self.group)
                | u32::from(self.heading) << 8
                | u32::from(self.publications) << 9,
        ]
    }

    pub(super) fn of([span, sort]: [u32; 2]) -> Kept {
        let [start, start_high, end, end_high] = span.to_le_bytes();
        let [group, flags, ..] = sort.to_le_bytes();
        Kept {
            group,
            heading: flags & 1 != 0,
            publications: flags & 2 != 0,
            start: u16::from_le_bytes([start, start_high]),
            end: u16::from_le_bytes([end, end_high]),
        }
    }
}

/// A run of rows a screen shows together: see [`Feed::parts`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    /// The group's heading row, on the group's first run.
    pub heading: Option<usize>,
    /// The run holds publications (else links: navigation and other).
    pub publications: bool,
    /// The rows, after the heading.
    pub rows: Range<usize>,
}

/// The parts of a list: see [`Feed::parts`].
pub struct Parts<'feed> {
    kept: &'feed [Kept],
    at: usize,
    /// The second pass, over the groups (the first is over group 0).
    groups: bool,
}

impl Iterator for Parts<'_> {
    type Item = Part;

    fn next(&mut self) -> Option<Part> {
        let kept = loop {
            match self.kept.get(self.at) {
                None if self.groups => return None,
                None => {
                    self.groups = true;
                    self.at = 0;
                }
                Some(kept) if (kept.group > 0) == self.groups => break kept,
                Some(_) => self.at += 1,
            }
        };
        self.at += 1;
        let start = usize::from(kept.start);
        Some(Part {
            heading: kept.heading.then_some(start),
            publications: kept.publications,
            rows: start + usize::from(kept.heading)..usize::from(kept.end),
        })
    }
}
