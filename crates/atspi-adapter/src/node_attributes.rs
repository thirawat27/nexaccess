// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Object attributes and states that have no AT-SPI interface of their own. The names are those
//! of the Core Accessibility API Mappings.

use accesskit::{AriaCurrent, AutoComplete, HasPopup, Invalid, Live, Role, SortDirection};
use accesskit_consumer::NodeRef;
use atspi_common::{State, StateSet};
use std::collections::HashMap;

use crate::table::is_table;

/// The ARIA role, for the roles that AT-SPI folds together: every landmark has the same AT-SPI
/// role, and this is how a screen reader tells "navigation" from "main".
fn aria_role(role: Role) -> Option<&'static str> {
    Some(match role {
        Role::Application => "application",
        Role::Banner | Role::Header => "banner",
        Role::Complementary => "complementary",
        Role::ContentInfo | Role::Footer => "contentinfo",
        Role::Feed => "feed",
        Role::Figure => "figure",
        Role::Form => "form",
        Role::Main => "main",
        Role::Navigation => "navigation",
        Role::RadioGroup => "radiogroup",
        Role::Region => "region",
        Role::RowGroup => "rowgroup",
        Role::Search => "search",
        Role::Switch => "switch",
        Role::DocAbstract => "doc-abstract",
        Role::DocAcknowledgements => "doc-acknowledgments",
        Role::DocAfterword => "doc-afterword",
        Role::DocAppendix => "doc-appendix",
        Role::DocBibliography => "doc-bibliography",
        Role::DocChapter => "doc-chapter",
        Role::DocConclusion => "doc-conclusion",
        Role::DocCredits => "doc-credits",
        Role::DocEndnotes => "doc-endnotes",
        Role::DocEpilogue => "doc-epilogue",
        Role::DocErrata => "doc-errata",
        Role::DocForeword => "doc-foreword",
        Role::DocGlossary => "doc-glossary",
        Role::DocIndex => "doc-index",
        Role::DocIntroduction => "doc-introduction",
        Role::DocPageList => "doc-pagelist",
        Role::DocPart => "doc-part",
        Role::DocPreface => "doc-preface",
        Role::DocPrologue => "doc-prologue",
        Role::DocToc => "doc-toc",
        _ => return None,
    })
}

pub(crate) fn add_attributes(node: &NodeRef<'_>, attributes: &mut HashMap<&'static str, String>) {
    let data = node.data();
    let mut set = |name, value: &str| {
        attributes.insert(name, value.to_string());
    };
    if let Some(role) = aria_role(node.role()) {
        set("xml-roles", role);
    }
    if let Some(description) = node.role_description() {
        set("roledescription", description);
    }
    if let Some(level) = node.level() {
        // Zero-based in AccessKit, one-based here, like the row and column below.
        set("level", &level.saturating_add(1).to_string());
    }
    if let Some(class) = node.class_name() {
        set("class", class);
    }
    if let Some(shortcut) = data.keyboard_shortcut() {
        set("keyshortcuts", shortcut);
    }
    if let Some(current) = node.aria_current() {
        let current = match current {
            AriaCurrent::False => None,
            AriaCurrent::True => Some("true"),
            AriaCurrent::Page => Some("page"),
            AriaCurrent::Step => Some("step"),
            AriaCurrent::Location => Some("location"),
            AriaCurrent::Date => Some("date"),
            AriaCurrent::Time => Some("time"),
        };
        if let Some(current) = current {
            set("current", current);
        }
    }
    if let Some(popup) = node.has_popup() {
        set(
            "haspopup",
            match popup {
                HasPopup::Menu => "menu",
                HasPopup::Listbox => "listbox",
                HasPopup::Tree => "tree",
                HasPopup::Grid => "grid",
                HasPopup::Dialog => "dialog",
            },
        );
    }
    if let Some(auto_complete) = data.auto_complete() {
        set(
            "autocomplete",
            match auto_complete {
                AutoComplete::Inline => "inline",
                AutoComplete::List => "list",
                AutoComplete::Both => "both",
            },
        );
    }
    if let Some(invalid) = data.invalid() {
        set(
            "invalid",
            match invalid {
                Invalid::True => "true",
                Invalid::Grammar => "grammar",
                Invalid::Spelling => "spelling",
            },
        );
    }
    if let Some(direction) = node.sort_direction() {
        set(
            "sort",
            match direction {
                SortDirection::Ascending => "ascending",
                SortDirection::Descending => "descending",
                SortDirection::Other => "other",
            },
        );
    }
    let live = match node.live() {
        Live::Off => None,
        Live::Polite => Some("polite"),
        Live::Assertive => Some("assertive"),
    };
    if let Some(live) = live {
        set("live", live);
        if node.is_live_atomic() {
            set("atomic", "true");
        }
    }
    if is_table(node) {
        // The Table interface counts the rows and columns that are there; a table that only
        // creates the visible ones says here how many there are in all.
        if let Some(count) = data.row_count() {
            set("rowcount", &count.to_string());
        }
        if let Some(count) = data.column_count() {
            set("colcount", &count.to_string());
        }
    }
    if let Some(index) = data.row_index() {
        set("rowindex", &index.saturating_add(1).to_string());
    }
    if let Some(index) = data.column_index() {
        set("colindex", &index.saturating_add(1).to_string());
    }
    if let Some(text) = node.row_index_text() {
        set("rowindextext", text);
    }
    if let Some(text) = node.column_index_text() {
        set("colindextext", text);
    }
}

pub(crate) fn add_states(node: &NodeRef<'_>, states: &mut StateSet) {
    let data = node.data();
    if let Some(expanded) = data.is_expanded() {
        states.insert(State::Expandable);
        states.insert(if expanded {
            State::Expanded
        } else {
            State::Collapsed
        });
    }
    if data.invalid().is_some() {
        states.insert(State::InvalidEntry);
    }
    if node.has_popup().is_some() {
        states.insert(State::HasPopup);
    }
    if data.auto_complete().is_some() {
        states.insert(State::SupportsAutocompletion);
    }
    if data.tooltip().is_some() {
        states.insert(State::HasTooltip);
    }
    if data.is_visited() {
        states.insert(State::Visited);
    }
    if node.role() == Role::DefaultButton {
        states.insert(State::IsDefault);
    }
    if node
        .aria_current()
        .is_some_and(|current| current != AriaCurrent::False)
    {
        states.insert(State::Active);
    }
}

/// The node's language, from itself or the nearest ancestor that has one, as a POSIX locale:
/// `pt-BR` becomes `pt_BR`.
pub(crate) fn locale(node: &NodeRef<'_>) -> String {
    let mut current = Some(*node);
    while let Some(node) = current {
        if let Some(language) = node.data().language() {
            return posix_locale(language);
        }
        current = node.parent();
    }
    String::new()
}

fn posix_locale(tag: &str) -> String {
    let mut parts = tag.split(['-', '_']);
    let language = parts.next().unwrap_or_default().to_ascii_lowercase();
    // A region is two letters or three digits; scripts and variants have no place in a locale.
    // A one-character part starts an extension, which can hold anything.
    let region = parts.take_while(|part| part.len() > 1).find(|part| {
        (part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
            || (part.len() == 3 && part.bytes().all(|b| b.is_ascii_digit()))
    });
    match region {
        Some(region) => format!("{language}_{}", region.to_ascii_uppercase()),
        None => language,
    }
}

#[cfg(test)]
mod tests {
    use super::posix_locale;

    #[test]
    fn language_tags_become_posix_locales() {
        for (tag, locale) in [
            ("th", "th"),
            ("pt-BR", "pt_BR"),
            ("zh-Hant-TW", "zh_TW"),
            ("es-419", "es_419"),
            ("en-us", "en_US"),
            ("en-u-ca-buddhist", "en"),
            ("", ""),
        ] {
            assert_eq!(posix_locale(tag), locale, "{tag}");
        }
    }
}
