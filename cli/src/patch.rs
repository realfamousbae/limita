//! One copy of the unified diff, with a second index for side-by-side display.
use std::ops::Range;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    File,
    Hunk,
    Meta,
    Context,
    Add,
    Remove,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Line {
    pub text: String,
    pub kind: Kind,
    pub old: Option<usize>,
    pub new: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Row {
    Full(usize),
    Pair(Option<usize>, Option<usize>),
}

#[derive(Default)]
pub struct Patch {
    pub lines: Vec<Line>,
    pub files: Vec<usize>,
    split: Vec<Row>,
    split_by_source: Vec<usize>,
    hunk: Hunk,
    // Consecutive left-hand rows still available for incoming additions.
    unpaired: Range<usize>,
}

impl Patch {
    pub fn append(&mut self, lines: Vec<String>) {
        self.lines.reserve(lines.len());
        self.split_by_source.reserve(lines.len());

        for text in lines {
            let source = self.lines.len();
            let line = self.hunk.consume(text);
            if line.kind == Kind::File {
                self.files.push(source);
            }

            let row = self.place(source, &line);
            self.split_by_source.push(row);
            self.lines.push(line);
        }
    }

    // Display removals immediately. Subsequent batches fill empty right-hand
    // cells in place, keeping all earlier row numbers and scroll anchors valid.
    fn place(&mut self, source: usize, line: &Line) -> usize {
        if line.kind == Kind::Add
            && let Some(left) = self.unpaired.next()
        {
            let Row::Pair(_, right) = &mut self.split[left] else {
                unreachable!("only removals can be paired")
            };
            *right = Some(source);
            return left;
        }

        let index = self.split.len();
        let row = match line.kind {
            Kind::Remove => {
                if self.unpaired.end != index {
                    self.unpaired = index..index;
                }
                self.unpaired.end += 1;
                Row::Pair(Some(source), None)
            }
            Kind::Add => Row::Pair(None, Some(source)),
            Kind::Context => {
                self.unpaired = 0..0;
                Row::Pair(Some(source), Some(source))
            }
            // A missing-final-newline marker can separate -old and +new.
            Kind::Meta if line.text.starts_with('\\') => Row::Full(source),
            _ => {
                self.unpaired = 0..0;
                Row::Full(source)
            }
        };

        self.split.push(row);
        index
    }

    pub fn row_count(&self, split: bool) -> usize {
        if split {
            self.split.len()
        } else {
            self.lines.len()
        }
    }

    pub fn row(&self, split: bool, index: usize) -> Row {
        if split {
            self.split[index]
        } else {
            Row::Full(index)
        }
    }

    pub fn row_for_line(&self, split: bool, source: usize) -> usize {
        if split {
            self.split_by_source[source]
        } else {
            source
        }
    }

    /// Index in `files`, given a line in the original diff.
    pub fn file_at(&self, source: usize) -> Option<usize> {
        if source >= self.lines.len() {
            return None;
        }

        self.files
            .partition_point(|&start| start <= source)
            .checked_sub(1)
    }
}

#[derive(Default)]
struct Side {
    next: usize,
    remaining: usize,
}

impl Side {
    fn parse(range: &str) -> Option<Self> {
        let (start, count) = range.split_once(',').unwrap_or((range, "1"));
        let next = start.parse().ok()?;
        let remaining = count.parse().ok()?;
        (next > 0 || remaining == 0).then_some(Self { next, remaining })
    }

    fn take(&mut self) -> usize {
        let line = self.next;
        self.remaining -= 1;
        self.next = line.saturating_add(1);
        line
    }
}

#[derive(Default)]
struct Hunk {
    old: Side,
    new: Side,
}

impl Hunk {
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix("@@ ")?.split_ascii_whitespace();
        let old = Side::parse(parts.next()?.strip_prefix('-')?)?;
        let new = Side::parse(parts.next()?.strip_prefix('+')?)?;
        (parts.next()? == "@@").then_some(Self { old, new })
    }

    fn consume(&mut self, text: String) -> Line {
        // Check the hunk ranges before interpreting signs. A source line
        // beginning with "--" or "++" looks just like a file header.
        let (kind, old, new) = match text.as_bytes().first() {
            Some(b'-') if self.old.remaining > 0 => (Kind::Remove, Some(self.old.take()), None),
            Some(b'+') if self.new.remaining > 0 => (Kind::Add, None, Some(self.new.take())),
            // diff.suppressBlankEmpty drops the prefix of blank context lines.
            Some(b' ') | None if self.old.remaining > 0 && self.new.remaining > 0 => {
                (Kind::Context, Some(self.old.take()), Some(self.new.take()))
            }
            Some(b'\\') => (Kind::Meta, None, None),
            _ => (self.start_section(&text), None, None),
        };

        Line {
            text,
            kind,
            old,
            new,
        }
    }

    fn start_section(&mut self, text: &str) -> Kind {
        if let Some(hunk) = Self::parse(text) {
            *self = hunk;
            return Kind::Hunk;
        }

        *self = Self::default();
        if text.starts_with("diff --git ") {
            Kind::File
        } else {
            Kind::Meta
        }
    }
}

#[cfg(test)]
mod tests;
