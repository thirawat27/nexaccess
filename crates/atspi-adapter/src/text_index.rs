// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Where the text runs of a node are in its text. AT-SPI counts the characters from the start of
//! the text, and accesskit_consumer goes through all runs before a position for each question, some
//! three times. A screen reader asks for a character, a word, a line and the format at every step.
//! What is here follows the same rules, which a test compares, and is kept until the tree changes.

use accesskit::{Node, NodeId, Role};
use accesskit_consumer::{FullNodeId, NodeRef, TextPosition, TreeState};
use atspi_common::Granularity;
use std::sync::{Mutex, OnceLock};

use crate::{ids::IdMap, text_attributes::invalid};

/// The text runs in `root`, in order.
pub(crate) fn text_runs<'a>(root: &NodeRef<'a>) -> impl Iterator<Item = NodeRef<'a>> + use<'a> {
    let mut children = Some(root.children());
    let mut outer = Vec::new();
    std::iter::from_fn(move || {
        while let Some(current) = &mut children {
            match current.next() {
                Some(child) if child.role() == Role::TextRun => return Some(child),
                Some(child) => outer.extend(children.replace(child.children())),
                None => children = outer.pop(),
            }
        }
        None
    })
}

/// The same as `position.to_global_usv_index()`, for a position in the text of `root`.
pub(crate) fn offset_of(root: &NodeRef<'_>, position: &TextPosition<'_>) -> usize {
    if !root.is_password_input() {
        let run = position.inner_node();
        let mut offset = 0;
        for other in text_runs(root) {
            let Some(text) = other.data().value() else {
                break;
            };
            if other.id() == run.id() {
                let lengths = run.data().character_lengths();
                let end: usize = lengths[..position.to_raw().character_index]
                    .iter()
                    .copied()
                    .map(usize::from)
                    .sum();
                return offset + text[..end].chars().count();
            }
            offset += text.chars().count();
        }
    }
    position.to_global_usv_index()
}

struct Run {
    id: FullNodeId,
    /// Of its first character in the whole text.
    start: u32,
    /// How many characters the application counts in it, some of which can be more than one here.
    characters: u32,
}

/// A run by its index, and a character in it.
type Place = (usize, usize);

/// Runs beside each other with the same format, from the first up to the last, and which
/// characters they are.
#[derive(Clone, Copy)]
struct Format {
    runs: (usize, usize),
    characters: (usize, usize),
}

pub(crate) struct TextIndex {
    runs: Vec<Run>,
    length: usize,
    places: OnceLock<IdMap<usize>>,
    /// Those that were asked for, in order.
    formats: Mutex<Vec<Format>>,
}

impl TextIndex {
    /// `None` for a password, whose text is masked or not depending on all of it, and if what the
    /// application says about its characters doesn't fit the text.
    pub(crate) fn new(root: &NodeRef<'_>) -> Option<Self> {
        if root.is_password_input() {
            return None;
        }
        let mut runs = Vec::with_capacity(root.child_ids().len());
        let mut length = 0;
        for run in text_runs(root) {
            let data = run.data();
            let (text, lengths) = (data.value()?, data.character_lengths());
            let mut end = 0;
            for length in lengths {
                end += usize::from(*length);
                if *length == 0 || !text.is_char_boundary(end) {
                    return None;
                }
            }
            if end != text.len() {
                return None;
            }
            runs.push(Run {
                id: run.id(),
                start: u32::try_from(length).ok()?,
                characters: u32::try_from(lengths.len()).ok()?,
            });
            length += text.chars().count();
        }
        // Offsets are `i32` on the bus.
        i32::try_from(length).ok()?;
        (!runs.is_empty()).then(|| Self {
            runs,
            length,
            places: OnceLock::new(),
            formats: Mutex::default(),
        })
    }

    pub(crate) fn length(&self) -> usize {
        self.length
    }

    fn start(&self, run: usize) -> usize {
        self.runs.get(run).map_or(self.length, |run| run.start as usize)
    }

    fn end_place(&self, run: usize) -> Place {
        (run, self.runs[run].characters as usize)
    }

    fn last(&self) -> usize {
        self.runs.len() - 1
    }

    fn node<'a>(&self, state: &'a TreeState, run: usize) -> NodeRef<'a> {
        state.node_by_id(self.runs[run].id).unwrap()
    }

    /// Whether the application counts the same characters in a run as AT-SPI.
    fn is_plain(&self, run: usize) -> bool {
        self.start(run + 1) - self.start(run) == self.runs[run].characters as usize
    }

    fn place_at(&self, state: &TreeState, offset: usize) -> Option<Place> {
        if offset >= self.length {
            return (offset == self.length).then(|| self.end_place(self.last()));
        }
        // The last one that starts there; those before it are empty.
        let run = self.runs.partition_point(|run| run.start as usize <= offset) - 1;
        let mut rest = offset - self.start(run);
        if self.is_plain(run) {
            return Some((run, rest));
        }
        let node = self.node(state, run);
        let mut text = node.data().value()?;
        for (character, length) in node.data().character_lengths().iter().enumerate() {
            let (first, others) = text.split_at(usize::from(*length));
            let count = first.chars().count();
            if rest < count {
                return Some((run, character));
            }
            rest -= count;
            text = others;
        }
        None
    }

    fn offset_at(&self, state: &TreeState, (run, character): Place) -> usize {
        let start = self.start(run);
        if self.is_plain(run) {
            return start + character;
        }
        let node = self.node(state, run);
        let lengths = &node.data().character_lengths()[..character];
        let end: usize = lengths.iter().copied().map(usize::from).sum();
        start + node.data().value().unwrap_or_default()[..end].chars().count()
    }

    /// The same as `position.to_global_usv_index()`.
    pub(crate) fn offset_of(&self, position: &TextPosition<'_>) -> usize {
        let node = position.inner_node();
        let places = self.places.get_or_init(|| {
            self.runs.iter().enumerate().map(|(place, run)| (run.id, place)).collect()
        });
        match places.get(&node.id()) {
            Some(run) => {
                self.offset_at(node.tree_state, (*run, position.to_raw().character_index))
            }
            None => position.to_global_usv_index(),
        }
    }

    fn slice(&self, state: &TreeState, start: usize, end: usize) -> String {
        let mut result = String::new();
        if start >= end {
            return result;
        }
        let first = self.runs.partition_point(|run| run.start as usize <= start) - 1;
        for run in first..self.runs.len() {
            let run_start = self.start(run);
            if run_start >= end {
                break;
            }
            let node = self.node(state, run);
            let text = node.data().value().unwrap_or_default();
            let count = self.start(run + 1) - run_start;
            let byte = |offset: usize| {
                let character = offset.saturating_sub(run_start);
                if character >= count {
                    text.len()
                } else if text.len() == count {
                    character
                } else {
                    text.char_indices().nth(character).map_or(text.len(), |(byte, _)| byte)
                }
            };
            result.push_str(&text[byte(start)..byte(end)]);
        }
        result
    }

    /// The same as the text of the range between two offsets; -1 is the end. `None` if one of them
    /// is out of range.
    pub(crate) fn text(&self, state: &TreeState, start: i32, end: i32) -> Option<String> {
        let find = |offset: i32| self.place_at(state, usize::try_from(offset).ok()?);
        let start = self.offset_at(state, find(start)?);
        let end = match end {
            -1 => self.length,
            end => self.offset_at(state, find(end)?),
        };
        Some(self.slice(state, start, end))
    }

    fn biased_to_start(&self, place: Place) -> Place {
        if place == self.end_place(place.0) && place.0 < self.last() {
            (place.0 + 1, 0)
        } else {
            place
        }
    }

    fn biased_to_end(&self, place: Place) -> Place {
        match place {
            (run, 0) if run > 0 => self.end_place(run - 1),
            _ => place,
        }
    }

    /// The first run of the line that `run` is in. `None` if the line isn't made of runs beside
    /// each other.
    fn line_start(&self, state: &TreeState, mut run: usize) -> Option<usize> {
        while let Some(previous) = self.node(state, run).data().previous_on_line() {
            run = run.checked_sub(1)?;
            self.is_local(state, run, previous)?;
        }
        Some(run)
    }

    /// The last run of the line that `run` is in, like [`Self::line_start`].
    fn line_end(&self, state: &TreeState, mut run: usize) -> Option<usize> {
        while let Some(next) = self.node(state, run).data().next_on_line() {
            run += 1;
            if run == self.runs.len() {
                return None;
            }
            self.is_local(state, run, next)?;
        }
        Some(run)
    }

    fn is_local(&self, state: &TreeState, run: usize, id: NodeId) -> Option<()> {
        (self.node(state, run).locate().0 == id).then_some(())
    }

    /// Whether a paragraph starts with `run`.
    fn starts_paragraph(&self, state: &TreeState, run: usize) -> bool {
        let Some(previous) = run.checked_sub(1) else {
            return true;
        };
        let previous = self.node(state, previous);
        self.node(state, run).data().previous_on_line().is_none()
            && previous.data().next_on_line().is_none()
            && previous.data().value().is_some_and(|text| text.ends_with('\n'))
    }

    fn word_start_before(&self, state: &TreeState, (run, character): Place) -> Place {
        let node = self.node(state, run);
        let starts = node.data().word_starts();
        let (Ok(index) | Err(index)) = starts.binary_search(&(character as u8));
        if let Some(index) = index.checked_sub(1) {
            return (run, starts[index].into());
        }
        if character != 0 && self.starts_paragraph(state, run) {
            return (run, 0);
        }
        for run in (0..run).rev() {
            if let Some(start) = self.node(state, run).data().word_starts().last() {
                return (run, (*start).into());
            }
            if self.starts_paragraph(state, run) {
                return (run, 0);
            }
        }
        (0, 0)
    }

    fn word_start_after(&self, state: &TreeState, place: Place) -> Place {
        let (run, character) = self.biased_to_start(place);
        let node = self.node(state, run);
        let starts = node.data().word_starts();
        let index = match starts.binary_search(&(character as u8)) {
            Ok(index) => index + 1,
            Err(index) => index,
        };
        if let Some(start) = starts.get(index) {
            return (run, (*start).into());
        }
        for run in run + 1..self.runs.len() {
            if self.starts_paragraph(state, run) {
                return (run, 0);
            }
            if let Some(start) = self.node(state, run).data().word_starts().first() {
                return (run, (*start).into());
            }
        }
        self.end_place(self.last())
    }

    /// The character, word or line at an offset with the offsets of its start and end, as
    /// `text_range_from_offset` finds it. `None` if that has to be asked, also for an offset that
    /// is out of range.
    pub(crate) fn string_at(
        &self,
        state: &TreeState,
        offset: i32,
        granularity: Granularity,
    ) -> Option<(String, usize, usize)> {
        let at = self.place_at(state, usize::try_from(offset).ok()?)?;
        let (start, end) = match granularity {
            Granularity::Char if at == self.end_place(self.last()) => (at, at),
            Granularity::Char => {
                let (run, character) = self.biased_to_start(at);
                (at, (run, character + 1))
            }
            Granularity::Word => {
                let is_start = at.1 == 0 && self.starts_paragraph(state, at.0)
                    || self
                        .node(state, at.0)
                        .data()
                        .word_starts()
                        .binary_search(&(at.1 as u8))
                        .is_ok();
                let start = if is_start { at } else { self.word_start_before(state, at) };
                (start, self.biased_to_end(self.word_start_after(state, start)))
            }
            Granularity::Line => {
                let is_start =
                    at.1 == 0 && self.node(state, at.0).data().previous_on_line().is_none();
                let start = if is_start {
                    at
                } else {
                    (self.line_start(state, self.biased_to_end(at).0)?, 0)
                };
                let start = if is_start { start } else { self.biased_to_start(start) };
                let end = self.line_end(state, self.biased_to_start(start).0)?;
                (start, self.end_place(end))
            }
            Granularity::Paragraph | Granularity::Sentence => return None,
        };
        // Offsets that don't fit the run are for the consumer to complain about.
        if start.1 > self.end_place(start.0).1 || end.1 > self.end_place(end.0).1 {
            return None;
        }
        let end_offset = self.offset_at(state, end);
        let start_offset = if self.biased_to_start(start) >= self.biased_to_start(end) {
            end_offset
        } else {
            self.offset_at(state, start)
        };
        Some((self.slice(state, start_offset, end_offset), start_offset, end_offset))
    }

    /// The run at an offset.
    pub(crate) fn run_at<'a>(&self, state: &'a TreeState, offset: i32) -> Option<NodeRef<'a>> {
        let (run, _) = self.place_at(state, usize::try_from(offset).ok()?)?;
        Some(self.node(state, run))
    }

    /// The run at an offset, and which characters around it look the same and have the same marks
    /// for spelling and grammar.
    pub(crate) fn format_at<'a>(
        &self,
        state: &'a TreeState,
        offset: i32,
    ) -> Option<(NodeRef<'a>, usize, usize)> {
        let (run, _) = self.place_at(state, usize::try_from(offset).ok()?)?;
        let node = self.node(state, run);
        let mut formats = self.formats.lock().unwrap();
        let next = formats.partition_point(|format| format.runs.0 <= run);
        let known = next.checked_sub(1).map(|last| formats[last]);
        let format = match known {
            Some(format) if run <= format.runs.1 => format,
            _ => {
                let format = self.find_format(state, run, &node);
                formats.insert(next, format);
                format
            }
        };
        Some((node, format.characters.0, format.characters.1))
    }

    fn find_format(&self, state: &TreeState, run: usize, node: &NodeRef<'_>) -> Format {
        let marks = invalid(node);
        let is_same = |other: &usize| {
            let other = self.node(state, *other);
            !looks_different(node, &other) && has_marks(node, &other, &marks)
        };
        let first = (0..run).rev().take_while(is_same).last().unwrap_or(run);
        let last = (run + 1..self.runs.len()).take_while(is_same).last().unwrap_or(run);
        Format {
            runs: (first, last),
            characters: (self.start(first), self.start(last + 1)),
        }
    }
}

fn has_marks(
    node: &NodeRef<'_>,
    other: &NodeRef<'_>,
    marks: &Option<crate::text_attributes::Invalid>,
) -> bool {
    let own = |node: &Node| (node.is_spelling_error(), node.is_grammar_error());
    (node.parent_id() == other.parent_id() && own(node.data()) == own(other.data()))
        || invalid(other) == *marks
}

/// The same as `NodeRef::text_attributes_differ` in accesskit_consumer, which is private. What two
/// runs in the same node don't have themselves is the same for both.
fn looks_different(a: &NodeRef<'_>, b: &NodeRef<'_>) -> bool {
    let is_beside = a.parent_id() == b.parent_id();
    macro_rules! differs {
        ($($name:ident),+) => {
            $(((!is_beside || a.data().$name() != b.data().$name()) && a.$name() != b.$name()))||+
        };
    }
    differs!(
        font_family,
        language,
        font_size,
        font_weight,
        background_color,
        foreground_color,
        overline,
        strikethrough,
        underline,
        text_align,
        vertical_offset
    )
}

#[cfg(test)]
mod tests {
    use super::{TextIndex, offset_of, text_runs};
    use crate::{
        text_attributes::{range_with_same_marks, text_attributes},
        util::{text_position_from_offset, text_range_from_offset, text_range_from_offsets},
    };
    use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::{NodeRef, Tree};
    use atspi_common::Granularity;

    /// The same numbers in each run of the tests.
    struct Random(u64);

    impl Random {
        fn below(&mut self, end: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (self.0 >> 33) % end
        }
    }

    const CHARACTERS: [&str; 8] = ["a", "b", " ", "\u{e01}", "e\u{301}", "\u{1f469}\u{200d}\u{1f467}", "c", "."];

    fn run(random: &mut Random, ends_paragraph: bool) -> Node {
        let mut node = Node::new(Role::TextRun);
        let mut characters: Vec<_> = (0..random.below(5))
            .map(|_| CHARACTERS[random.below(8) as usize])
            .collect();
        if ends_paragraph {
            characters.push(if random.below(4) == 0 { "\r\n" } else { "\n" });
        }
        node.set_word_starts(
            (0..characters.len() as u8).filter(|_| random.below(3) == 0).collect::<Vec<_>>(),
        );
        node.set_character_lengths(
            characters.iter().map(|character| character.len() as u8).collect::<Vec<_>>(),
        );
        node.set_value(characters.concat());
        match random.below(6) {
            0 => node.set_font_size(20.0),
            1 => node.set_is_spelling_error(),
            _ => {}
        }
        node
    }

    /// Lines of one or more runs, some of them in a link or a paragraph with a format of its own.
    fn tree(random: &mut Random) -> Tree {
        let mut nodes = Vec::new();
        let mut ids = Vec::new();
        for line in 0..1 + random.below(5) {
            let length = 1 + random.below(3);
            for place in 0..length {
                let id = 100 + line * 10 + place;
                let is_last = place + 1 == length;
                let ends_paragraph = is_last && random.below(2) == 0;
                let mut run = run(random, ends_paragraph);
                if place > 0 {
                    run.set_previous_on_line(NodeId(id - 1));
                }
                if !is_last {
                    run.set_next_on_line(NodeId(id + 1));
                }
                nodes.push((NodeId(id), run));
                if random.below(3) == 0 {
                    let mut around = Node::new(Role::Link);
                    around.set_children([NodeId(id)]);
                    if random.below(2) == 0 {
                        around.set_font_size(20.0);
                    }
                    nodes.push((NodeId(id + 1000), around));
                    ids.push(NodeId(id + 1000));
                } else {
                    ids.push(NodeId(id));
                }
            }
        }
        let mut input = Node::new(Role::MultilineTextInput);
        input.set_children(ids);
        nodes.push((NodeId(1), input));
        let mut root = Node::new(Role::Window);
        root.set_children([NodeId(1)]);
        nodes.push((NodeId(0), root));
        let update = TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(NodeId(0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        };
        Tree::new(update, true)
    }

    fn input(tree: &Tree) -> NodeRef<'_> {
        tree.state().root().children().next().unwrap()
    }

    #[test]
    fn same_as_the_positions_of_accesskit_consumer() {
        let mut random = Random(1);
        let mut asked = 0;
        for case in 0..300 {
            let tree = tree(&mut random);
            let state = tree.state();
            let input = input(&tree);
            let index = TextIndex::new(&input).unwrap();
            let length = input.document_range().end().to_global_usv_index();
            assert_eq!(index.length(), length);
            for run in text_runs(&input) {
                assert_eq!(run.role(), Role::TextRun);
            }
            for offset in 0..=length as i32 {
                let context = format!("tree {case}, offset {offset}");
                let position = text_position_from_offset(&input, offset).unwrap();
                assert_eq!(index.offset_of(&position), position.to_global_usv_index());
                assert_eq!(offset_of(&input, &position), position.to_global_usv_index());
                for granularity in [Granularity::Char, Granularity::Word, Granularity::Line] {
                    let range = text_range_from_offset(&input, offset, granularity).unwrap();
                    let expected = (
                        range.text(),
                        range.start().to_global_usv_index(),
                        range.end().to_global_usv_index(),
                    );
                    let found = index.string_at(state, offset, granularity);
                    assert_eq!(found, Some(expected), "{context}, {granularity:?}");
                    asked += 1;
                }
                let start = if position.is_format_start() {
                    position
                } else {
                    position.backward_to_format_start()
                };
                let expected = range_with_same_marks(
                    &input,
                    position.inner_node(),
                    start.to_global_usv_index(),
                    position.forward_to_format_end().to_global_usv_index(),
                );
                let (run, start, end) = index.format_at(state, offset).unwrap();
                assert_eq!((start, end), expected, "{context}");
                assert_eq!(
                    text_attributes(&run, None),
                    text_attributes(position.inner_node(), None)
                );
                for end in (-1..=length as i32).step_by(3) {
                    assert_eq!(
                        index.text(state, offset, end),
                        text_range_from_offsets(&input, offset, end).map(|range| range.text()),
                        "{context} to {end}"
                    );
                }
            }
            for offset in [-1, length as i32 + 1] {
                assert_eq!(index.string_at(state, offset, Granularity::Char), None);
                assert_eq!(index.text(state, offset, -1), None);
                assert!(index.format_at(state, offset).is_none());
            }
        }
        assert!(asked > 5_000);
    }

    #[test]
    fn what_does_not_fit_its_text_is_not_indexed() {
        let is_indexed = |role, text: &str, lengths: &[u8]| {
            let mut run = Node::new(Role::TextRun);
            run.set_value(text);
            run.set_character_lengths(lengths);
            let mut input = Node::new(role);
            input.set_children([NodeId(1)]);
            let update = TreeUpdate {
                nodes: vec![(NodeId(0), input), (NodeId(1), run)],
                tree: Some(TreeInfo::new(NodeId(0))),
                tree_id: TreeId::ROOT,
                focus: NodeId(0),
            };
            let tree = Tree::new(update, true);
            TextIndex::new(&tree.state().root()).is_some()
        };
        assert!(is_indexed(Role::TextInput, "a\u{e01}", &[1, 3]));
        assert!(!is_indexed(Role::TextInput, "a\u{e01}", &[1, 1]));
        assert!(!is_indexed(Role::TextInput, "a\u{e01}", &[1]));
        assert!(!is_indexed(Role::TextInput, "a\u{e01}", &[1, 3, 1]));
        assert!(!is_indexed(Role::PasswordInput, "a\u{e01}", &[1, 3]));
    }
}
