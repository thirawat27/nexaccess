// Copyright 2022 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-macos: tables, expand/collapse, custom actions, the title UI element,
// AXInvalid, heading levels, outline rows, custom rotors, table columns, AXLanguage,
// AXDescription, searches in web content, dimmed controls, links in text, check marks of menu
// items, the window, the focus of inactive windows, and keyboard shortcuts. See NOTICE.md.

// Derived from Chromium's accessibility abstraction.
// Copyright 2018 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE.chromium file.

#![allow(non_upper_case_globals)]

use accesskit::{
    Action, ActionData, ActionRequest, Invalid, Orientation, Role, TextAlign, TextSelection,
    Toggled,
};
use accesskit_consumer::{FilterResult, FullNodeId, NodeRef, Tree, TreeState};
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::{
    NSArray, NSAttributedString, NSCopying, NSDictionary, NSInteger, NSMutableAttributedString,
    NSMutableDictionary, NSNumber, NSObject, NSObjectProtocol, NSPoint, NSRange, NSRect, NSString,
    NSURL, ns_string,
};
use std::rc::{Rc, Weak};

use crate::{
    column::{self, PlatformColumn},
    context::Context,
    filters::{controls, filter, items, label, labelled_by, selection_container},
    outline, rotor,
    search::Search,
    table,
    util::*,
};

const SCROLL_TO_VISIBLE_ACTION: &str = "AXScrollToVisible";
const ELEMENTS_FOR_SEARCH: &str = "AXUIElementsForSearchPredicate";
const ELEMENT_COUNT_FOR_SEARCH: &str = "AXUIElementCountForSearchPredicate";

fn ns_role(node: &NodeRef) -> &'static NSAccessibilityRole {
    let role = node.role();
    // TODO: Handle special cases.
    unsafe {
        match role {
            Role::Unknown => NSAccessibilityUnknownRole,
            Role::TextRun => NSAccessibilityUnknownRole,
            Role::Cell | Role::GridCell => NSAccessibilityCellRole,
            Role::Label => NSAccessibilityStaticTextRole,
            Role::Image => NSAccessibilityImageRole,
            Role::Link => NSAccessibilityLinkRole,
            Role::Row => NSAccessibilityRowRole,
            Role::ListItem => NSAccessibilityGroupRole,
            Role::ListMarker => ns_string!("AXListMarker"),
            Role::TreeItem => NSAccessibilityRowRole,
            Role::ListBoxOption => NSAccessibilityStaticTextRole,
            Role::MenuItem => NSAccessibilityMenuItemRole,
            Role::MenuListOption => NSAccessibilityMenuItemRole,
            Role::Paragraph => NSAccessibilityGroupRole,
            Role::GenericContainer => NSAccessibilityUnknownRole,
            Role::CheckBox => NSAccessibilityCheckBoxRole,
            Role::RadioButton => NSAccessibilityRadioButtonRole,
            Role::TextInput
            | Role::SearchInput
            | Role::EmailInput
            | Role::NumberInput
            | Role::PasswordInput
            | Role::PhoneNumberInput
            | Role::UrlInput => NSAccessibilityTextFieldRole,
            Role::Button => {
                if node.toggled().is_some() {
                    NSAccessibilityCheckBoxRole
                } else {
                    NSAccessibilityButtonRole
                }
            }
            Role::DefaultButton => NSAccessibilityButtonRole,
            Role::Pane => NSAccessibilityUnknownRole,
            Role::RowHeader => NSAccessibilityCellRole,
            Role::ColumnHeader => NSAccessibilityCellRole,
            Role::RowGroup => NSAccessibilityGroupRole,
            Role::List => NSAccessibilityListRole,
            Role::Table => NSAccessibilityTableRole,
            Role::LayoutTableCell => NSAccessibilityGroupRole,
            Role::LayoutTableRow => NSAccessibilityGroupRole,
            Role::LayoutTable => NSAccessibilityGroupRole,
            Role::Switch => NSAccessibilityCheckBoxRole,
            Role::Menu => NSAccessibilityMenuRole,
            Role::MultilineTextInput => NSAccessibilityTextAreaRole,
            Role::DateInput | Role::DateTimeInput | Role::WeekInput | Role::MonthInput => {
                ns_string!("AXDateField")
            }
            Role::TimeInput => ns_string!("AXTimeField"),
            Role::Abbr => NSAccessibilityGroupRole,
            Role::Alert => NSAccessibilityGroupRole,
            Role::AlertDialog => NSAccessibilityWindowRole,
            Role::Application => NSAccessibilityGroupRole,
            Role::Article => NSAccessibilityGroupRole,
            Role::Audio => NSAccessibilityGroupRole,
            Role::Banner => NSAccessibilityGroupRole,
            Role::Blockquote => NSAccessibilityGroupRole,
            Role::Canvas => NSAccessibilityImageRole,
            Role::Caption => NSAccessibilityGroupRole,
            Role::Caret => NSAccessibilityUnknownRole,
            Role::Code => NSAccessibilityGroupRole,
            Role::ColorWell => NSAccessibilityColorWellRole,
            Role::ComboBox => NSAccessibilityPopUpButtonRole,
            Role::EditableComboBox => NSAccessibilityComboBoxRole,
            Role::Complementary => NSAccessibilityGroupRole,
            Role::Comment => NSAccessibilityGroupRole,
            Role::ContentDeletion => NSAccessibilityGroupRole,
            Role::ContentInsertion => NSAccessibilityGroupRole,
            Role::ContentInfo => NSAccessibilityGroupRole,
            Role::Definition => NSAccessibilityGroupRole,
            Role::DescriptionList => NSAccessibilityListRole,
            Role::Details => NSAccessibilityGroupRole,
            Role::Dialog => NSAccessibilityWindowRole,
            Role::DisclosureTriangle => NSAccessibilityButtonRole,
            Role::Document => NSAccessibilityGroupRole,
            Role::EmbeddedObject => NSAccessibilityGroupRole,
            Role::Emphasis => NSAccessibilityGroupRole,
            Role::Feed => NSAccessibilityUnknownRole,
            Role::FigureCaption => NSAccessibilityGroupRole,
            Role::Figure => NSAccessibilityGroupRole,
            Role::Footer => NSAccessibilityGroupRole,
            Role::Form => NSAccessibilityGroupRole,
            Role::Grid => NSAccessibilityTableRole,
            Role::Group => NSAccessibilityGroupRole,
            Role::Header => NSAccessibilityGroupRole,
            Role::Heading => ns_string!("AXHeading"),
            Role::Iframe => NSAccessibilityGroupRole,
            Role::IframePresentational => NSAccessibilityGroupRole,
            Role::ImeCandidate => NSAccessibilityUnknownRole,
            Role::Keyboard => NSAccessibilityUnknownRole,
            Role::Legend => NSAccessibilityGroupRole,
            Role::LineBreak => NSAccessibilityGroupRole,
            Role::ListBox => NSAccessibilityListRole,
            Role::Log => NSAccessibilityGroupRole,
            Role::Main => NSAccessibilityGroupRole,
            Role::Mark => NSAccessibilityGroupRole,
            Role::Marquee => NSAccessibilityGroupRole,
            Role::Math => NSAccessibilityGroupRole,
            Role::MenuBar => NSAccessibilityMenuBarRole,
            Role::MenuItemCheckBox => NSAccessibilityMenuItemRole,
            Role::MenuItemRadio => NSAccessibilityMenuItemRole,
            Role::MenuListPopup => NSAccessibilityMenuRole,
            Role::Meter => NSAccessibilityLevelIndicatorRole,
            Role::Navigation => NSAccessibilityGroupRole,
            Role::Note => NSAccessibilityGroupRole,
            Role::PluginObject => NSAccessibilityGroupRole,
            Role::ProgressIndicator => NSAccessibilityProgressIndicatorRole,
            Role::RadioGroup => NSAccessibilityRadioGroupRole,
            Role::Region => NSAccessibilityGroupRole,
            Role::RootWebArea => ns_string!("AXWebArea"),
            Role::Ruby => NSAccessibilityGroupRole,
            Role::RubyAnnotation => NSAccessibilityUnknownRole,
            Role::ScrollBar => NSAccessibilityScrollBarRole,
            Role::ScrollView => NSAccessibilityUnknownRole,
            Role::Search => NSAccessibilityGroupRole,
            Role::Section => NSAccessibilityGroupRole,
            Role::SectionFooter => NSAccessibilityGroupRole,
            Role::SectionHeader => NSAccessibilityGroupRole,
            Role::Slider => NSAccessibilitySliderRole,
            Role::SpinButton => NSAccessibilityIncrementorRole,
            Role::Splitter => NSAccessibilitySplitterRole,
            Role::Status => NSAccessibilityGroupRole,
            Role::Strong => NSAccessibilityGroupRole,
            Role::Suggestion => NSAccessibilityGroupRole,
            Role::SvgRoot => NSAccessibilityGroupRole,
            Role::Tab => NSAccessibilityRadioButtonRole,
            Role::TabList => NSAccessibilityTabGroupRole,
            Role::TabPanel => NSAccessibilityGroupRole,
            Role::Term => NSAccessibilityGroupRole,
            Role::Time => NSAccessibilityGroupRole,
            Role::Timer => NSAccessibilityGroupRole,
            Role::TitleBar => NSAccessibilityStaticTextRole,
            Role::Toolbar => NSAccessibilityToolbarRole,
            Role::Tooltip => NSAccessibilityGroupRole,
            Role::Tree => NSAccessibilityOutlineRole,
            Role::TreeGrid => NSAccessibilityTableRole,
            Role::Video => NSAccessibilityGroupRole,
            Role::WebView => NSAccessibilityUnknownRole,
            // Use the group role for Role::Window, since the NSWindow
            // provides the top-level accessibility object for the window.
            Role::Window => NSAccessibilityGroupRole,
            Role::PdfActionableHighlight => NSAccessibilityButtonRole,
            Role::PdfRoot => NSAccessibilityGroupRole,
            Role::GraphicsDocument => NSAccessibilityGroupRole,
            Role::GraphicsObject => NSAccessibilityGroupRole,
            Role::GraphicsSymbol => NSAccessibilityImageRole,
            Role::DocAbstract => NSAccessibilityGroupRole,
            Role::DocAcknowledgements => NSAccessibilityGroupRole,
            Role::DocAfterword => NSAccessibilityGroupRole,
            Role::DocAppendix => NSAccessibilityGroupRole,
            Role::DocBackLink => NSAccessibilityLinkRole,
            Role::DocBiblioEntry => NSAccessibilityGroupRole,
            Role::DocBibliography => NSAccessibilityGroupRole,
            Role::DocBiblioRef => NSAccessibilityGroupRole,
            Role::DocChapter => NSAccessibilityGroupRole,
            Role::DocColophon => NSAccessibilityGroupRole,
            Role::DocConclusion => NSAccessibilityGroupRole,
            Role::DocCover => NSAccessibilityImageRole,
            Role::DocCredit => NSAccessibilityGroupRole,
            Role::DocCredits => NSAccessibilityGroupRole,
            Role::DocDedication => NSAccessibilityGroupRole,
            Role::DocEndnote => NSAccessibilityGroupRole,
            Role::DocEndnotes => NSAccessibilityGroupRole,
            Role::DocEpigraph => NSAccessibilityGroupRole,
            Role::DocEpilogue => NSAccessibilityGroupRole,
            Role::DocErrata => NSAccessibilityGroupRole,
            Role::DocExample => NSAccessibilityGroupRole,
            Role::DocFootnote => NSAccessibilityGroupRole,
            Role::DocForeword => NSAccessibilityGroupRole,
            Role::DocGlossary => NSAccessibilityGroupRole,
            Role::DocGlossRef => NSAccessibilityLinkRole,
            Role::DocIndex => NSAccessibilityGroupRole,
            Role::DocIntroduction => NSAccessibilityGroupRole,
            Role::DocNoteRef => NSAccessibilityLinkRole,
            Role::DocNotice => NSAccessibilityGroupRole,
            Role::DocPageBreak => NSAccessibilitySplitterRole,
            Role::DocPageFooter => NSAccessibilityGroupRole,
            Role::DocPageHeader => NSAccessibilityGroupRole,
            Role::DocPageList => NSAccessibilityGroupRole,
            Role::DocPart => NSAccessibilityGroupRole,
            Role::DocPreface => NSAccessibilityGroupRole,
            Role::DocPrologue => NSAccessibilityGroupRole,
            Role::DocPullquote => NSAccessibilityGroupRole,
            Role::DocQna => NSAccessibilityGroupRole,
            Role::DocSubtitle => ns_string!("AXHeading"),
            Role::DocTip => NSAccessibilityGroupRole,
            Role::DocToc => NSAccessibilityGroupRole,
            Role::ListGrid => NSAccessibilityUnknownRole,
            Role::Terminal => NSAccessibilityTextAreaRole,
        }
    }
}

fn label_is_exposed_in_value(role: Role) -> bool {
    matches!(
        role,
        Role::Label
            | Role::ListBoxOption
            | Role::ListMarker
            | Role::MenuListOption
            | Role::TitleBar
    )
}

fn ns_sub_role(node: &NodeRef) -> Option<&'static NSAccessibilitySubrole> {
    let role = node.role();

    unsafe {
        match role {
            Role::Alert => Some(ns_string!("AXApplicationAlert")),
            Role::AlertDialog => Some(NSAccessibilityDialogSubrole),
            Role::Application => Some(ns_string!("AXWebApplication")),
            Role::Article => Some(ns_string!("AXDocumentArticle")),
            Role::Banner => Some(ns_string!("AXLandmarkBanner")),
            Role::Button if node.toggled().is_some() => Some(NSAccessibilityToggleSubrole),
            Role::Code => Some(ns_string!("AXCodeStyleGroup")),
            Role::Complementary => Some(ns_string!("AXLandmarkComplementary")),
            Role::ContentDeletion => Some(ns_string!("AXDeleteStyleGroup")),
            Role::ContentInsertion => Some(ns_string!("AXInsertStyleGroup")),
            Role::ContentInfo => Some(ns_string!("AXLandmarkContentInfo")),
            Role::Definition => Some(ns_string!("AXDefinition")),
            Role::Dialog => Some(NSAccessibilityDialogSubrole),
            Role::Document => Some(ns_string!("AXDocument")),
            Role::Emphasis => Some(ns_string!("AXEmphasisStyleGroup")),
            Role::Feed => Some(ns_string!("AXApplicationGroup")),
            Role::Footer => Some(ns_string!("AXLandmarkContentInfo")),
            Role::Form => Some(ns_string!("AXLandmarkForm")),
            Role::GraphicsDocument => Some(ns_string!("AXDocument")),
            Role::Group => Some(ns_string!("AXApplicationGroup")),
            Role::Header => Some(ns_string!("AXLandmarkBanner")),
            Role::Log => Some(ns_string!("AXApplicationLog")),
            Role::Main => Some(ns_string!("AXLandmarkMain")),
            Role::Marquee => Some(ns_string!("AXApplicationMarquee")),
            Role::Math => Some(ns_string!("AXDocumentMath")),
            Role::Meter => Some(ns_string!("AXMeter")),
            Role::Navigation => Some(ns_string!("AXLandmarkNavigation")),
            Role::Note => Some(ns_string!("AXDocumentNote")),
            Role::PasswordInput => Some(NSAccessibilitySecureTextFieldSubrole),
            Role::Region => Some(ns_string!("AXLandmarkRegion")),
            Role::Search => Some(ns_string!("AXLandmarkSearch")),
            Role::SearchInput => Some(NSAccessibilitySearchFieldSubrole),
            Role::SectionFooter => Some(ns_string!("AXSectionFooter")),
            Role::SectionHeader => Some(ns_string!("AXSectionHeader")),
            Role::Status => Some(ns_string!("AXApplicationStatus")),
            Role::Strong => Some(ns_string!("AXStrongStyleGroup")),
            Role::Switch => Some(NSAccessibilitySwitchSubrole),
            Role::Tab => Some(NSAccessibilityTabButtonSubrole),
            Role::TabPanel => Some(ns_string!("AXTabPanel")),
            Role::Term => Some(ns_string!("AXTerm")),
            Role::Time => Some(ns_string!("AXTimeGroup")),
            Role::Timer => Some(ns_string!("AXApplicationTimer")),
            Role::TreeItem => Some(NSAccessibilityOutlineRowSubrole),
            Role::Tooltip => Some(ns_string!("AXUserInterfaceTooltip")),
            _ => None,
        }
    }
}

pub(crate) fn can_be_focused(node: &NodeRef) -> bool {
    filter(node) == FilterResult::Include && node.role() != Role::Window
}

/// The node that has the focus in its view, also while the window is not the active one: AppKit
/// tells the first responder of every window. Notifications are only for the active window.
pub(crate) fn focus_in_view(state: &TreeState) -> Option<NodeRef<'_>> {
    let focused = state.focus_in_tree();
    let focused = focused.active_descendant().unwrap_or(focused);
    can_be_focused(&focused).then_some(focused)
}

/// The window of the view. The view's accessibility parent is something else if the view is in a
/// scroll view or a split view.
fn window_of(context: &Context) -> Option<Retained<AnyObject>> {
    let window = context.view.load()?.window()?;
    Some(Retained::into_super(Retained::into_super(
        Retained::into_super(window),
    )))
}

/// The check mark of a menu item. VoiceOver doesn't read the value of one.
fn menu_item_mark(node: &NodeRef) -> Option<&'static NSString> {
    let is_menu_item = matches!(
        node.role(),
        Role::MenuItem | Role::MenuItemCheckBox | Role::MenuItemRadio
    );
    (is_menu_item && node.toggled() == Some(Toggled::True)).then(|| ns_string!("✓"))
}

/// The link that a text run of `text` is in, if it is one of those in that text.
fn link_around<'a>(run: &NodeRef<'a>, text: &NodeRef) -> Option<NodeRef<'a>> {
    std::iter::successors(run.parent(), |node| node.parent())
        .take_while(|node| node.id() != text.id())
        .find(|node| node.role() == Role::Link)
}

fn can_replace_selected_text(node: &NodeRef) -> bool {
    node.supports_text_ranges()
        && !node.is_read_only()
        && node.supports_action(Action::ReplaceSelectedText, &filter)
}

/// Whether `node` is a disabled control that would be pressed if it weren't.
///
/// A disabled `NSButton` still lists the press, which is how VoiceOver knows to say "dimmed"; it
/// says "no action available" for a control without actions. Programs often leave `Click` out of a
/// disabled control.
fn is_dimmed_control(node: &NodeRef) -> bool {
    if !node.is_disabled() {
        return false;
    }
    let role = ns_role(node);
    unsafe {
        [
            NSAccessibilityButtonRole,
            NSAccessibilityCheckBoxRole,
            NSAccessibilityLinkRole,
            NSAccessibilityMenuItemRole,
            NSAccessibilityPopUpButtonRole,
            NSAccessibilityRadioButtonRole,
        ]
        .contains(&role)
    }
}

/// Whether `node` or something it is in is marked as a spelling error, as the consumer finds the
/// other text attributes.
fn is_spelling_error(node: &NodeRef) -> bool {
    let mut current = Some(*node);
    while let Some(node) = current {
        if node.data().is_spelling_error() {
            return true;
        }
        current = node.parent();
    }
    false
}

/// The methods for text, which only a node with text has.
fn is_text_selector(selector: Sel) -> bool {
    selector == sel!(accessibilityNumberOfCharacters)
        || selector == sel!(accessibilitySelectedText)
        || selector == sel!(accessibilitySelectedTextRange)
        || selector == sel!(accessibilityVisibleCharacterRange)
        || selector == sel!(accessibilityInsertionPointLineNumber)
        || selector == sel!(accessibilityRangeForLine:)
        || selector == sel!(accessibilityRangeForPosition:)
        || selector == sel!(accessibilityStringForRange:)
        || selector == sel!(accessibilityAttributedStringForRange:)
        || selector == sel!(accessibilityFrameForRange:)
        || selector == sel!(accessibilityLineForIndex:)
        || selector == sel!(accessibilityRangeForIndex:)
        || selector == sel!(accessibilityStyleRangeForIndex:)
        || selector == sel!(setAccessibilitySelectedTextRange:)
}

#[derive(PartialEq)]
pub(crate) enum Value {
    Number(f64),
    String(String),
    Toggled(Toggled),
}

pub(crate) struct NodeWrapper<'a>(pub(crate) &'a NodeRef<'a>);

impl NodeWrapper<'_> {
    fn is_root(&self) -> bool {
        self.0.is_root()
    }

    pub(crate) fn title(&self) -> Option<String> {
        if self.is_root() && self.0.role() == Role::Window {
            // If the group element that we expose for the top-level window
            // includes a title, VoiceOver behavior is broken.
            return None;
        }
        if label_is_exposed_in_value(self.0.role()) {
            return None;
        }
        label(self.0)
    }

    /// What VoiceOver reads links and groups by. Other elements it reads by their title, and it
    /// would say the name of a text field or slider twice if they had both.
    fn ax_description(&self) -> Option<String> {
        let role = ns_role(self.0);
        if unsafe { role == NSAccessibilityLinkRole || role == NSAccessibilityGroupRole } {
            self.title()
        } else {
            None
        }
    }

    pub(crate) fn label(&self) -> Option<String> {
        if self.0.label_comes_from_value() {
            self.0.value()
        } else {
            label(self.0)
        }
    }

    pub(crate) fn description(&self) -> Option<String> {
        self.0.description()
    }

    pub(crate) fn placeholder(&self) -> Option<&str> {
        self.0.placeholder()
    }

    pub(crate) fn value(&self) -> Option<Value> {
        if let Some(toggled) = self.0.toggled() {
            return Some(Value::Toggled(toggled));
        }
        if self.0.role() == Role::Tab {
            // On Mac, tabs are exposed as radio buttons, and are treated as checkable.
            // Also, `Node::is_selected` is mapped to checked via `accessibilityValue`.
            return Some(Value::Toggled(self.0.is_selected().unwrap_or(false).into()));
        }
        if label_is_exposed_in_value(self.0.role()) {
            if let Some(label) = label(self.0) {
                return Some(Value::String(label));
            }
        }
        if self.0.role() == Role::Heading && self.0.value().is_none() {
            // As in Chromium and WebKit, VoiceOver reads a heading's level from its value.
            // AccessKit counts levels from 0.
            if let Some(level) = self.0.level() {
                return Some(Value::Number(level as f64 + 1.0));
            }
        }
        if self.value_description().is_none() {
            if let Some(value) = self.0.value() {
                return Some(Value::String(value));
            }
        }
        if let Some(value) = self.0.numeric_value() {
            return Some(Value::Number(value));
        }
        None
    }

    /// What VoiceOver reads instead of the number that is the value of such a control, as in
    /// Chromium and WebKit.
    pub(crate) fn value_description(&self) -> Option<String> {
        let has_range = match self.0.role() {
            Role::Meter
            | Role::ProgressIndicator
            | Role::ScrollBar
            | Role::Slider
            | Role::SpinButton => true,
            // Only a focusable splitter can be moved.
            Role::Splitter => self.0.is_focusable(&filter),
            _ => false,
        };
        if !has_range || self.0.numeric_value().is_none() {
            return None;
        }
        self.0.value()
    }

    pub(crate) fn supports_text_ranges(&self) -> bool {
        self.0.supports_text_ranges()
    }

    pub(crate) fn raw_text_selection(&self) -> Option<&TextSelection> {
        self.0.raw_text_selection()
    }

    fn is_container_with_selectable_children(&self) -> bool {
        self.0.is_container_with_selectable_children() && self.0.role() != Role::TabList
    }

    pub(crate) fn is_item_like(&self) -> bool {
        (self.0.is_item_like() && self.0.role() != Role::Tab)
            || (table::is_row(self.0.role()) && selection_container(self.0).is_some())
    }
}

#[derive(Debug)]
pub(crate) struct PlatformNodeIvars {
    context: Weak<Context>,
    node_id: FullNodeId,
}

define_class!(
    #[unsafe(super(NSAccessibilityElement, NSObject))]
    #[name = "AccessKitNode"]
    #[ivars = PlatformNodeIvars]
    #[derive(Debug)]
    pub(crate) struct PlatformNode;

    impl PlatformNode {
        #[unsafe(method_id(accessibilityParent))]
        fn parent(&self) -> Option<Retained<AnyObject>> {
            self.resolve_with_context(|node, _, context| {
                if let Some(parent) = node.filtered_parent(&filter) {
                    Some(Retained::into_super(Retained::into_super(Retained::into_super(context.get_or_create_platform_node(parent.id())))))
                } else {
                    context
                        .view
                        .load()
                        .and_then(|view| NSAccessibility::accessibilityParent(&*view))
                }
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityWindow))]
        fn window(&self) -> Option<Retained<AnyObject>> {
            self.resolve_with_context(|_, _, context| window_of(context))
                .flatten()
        }

        #[unsafe(method_id(accessibilityTopLevelUIElement))]
        fn top_level(&self) -> Option<Retained<AnyObject>> {
            self.resolve_with_context(|_, _, context| window_of(context))
                .flatten()
        }

        #[unsafe(method_id(accessibilityChildren))]
        fn children(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            self.children_internal()
        }

        #[unsafe(method_id(accessibilityChildrenInNavigationOrder))]
        fn children_in_navigation_order(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            // For now, we assume the children are in navigation order.
            self.children_internal()
        }

        #[unsafe(method_id(accessibilitySelectedChildren))]
        fn selected_children(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            self.resolve_with_context(|node, _, context| {
                let wrapper = NodeWrapper(node);
                if !wrapper.is_container_with_selectable_children() {
                    return None;
                }
                let platform_nodes = items(node)
                    .filter(|item| item.is_selected() == Some(true))
                    .map(|child| context.get_or_create_platform_node(child.id()))
                    .collect::<Vec<Retained<PlatformNode>>>();
                Some(NSArray::from_retained_slice(&platform_nodes))
            })
            .flatten()
        }

        #[unsafe(method(accessibilityFrame))]
        fn frame(&self) -> NSRect {
            self.resolve_with_context(|node, _, context| {
                let view = match context.view.load() {
                    Some(view) => view,
                    None => {
                        return NSRect::ZERO;
                    }
                };

                node.bounding_box().map_or_else(
                    || {
                        if node.is_root() {
                            NSAccessibility::accessibilityFrame(&*view)
                        } else {
                            NSRect::ZERO
                        }
                    },
                    |rect| to_ns_rect(&view, rect),
                )
            })
            .unwrap_or(NSRect::ZERO)
        }

        #[unsafe(method_id(accessibilityRole))]
        fn role(&self) -> Retained<NSAccessibilityRole> {
            self.resolve(ns_role)
                .unwrap_or(unsafe { NSAccessibilityUnknownRole })
                .copy()
        }

        #[unsafe(method_id(accessibilitySubrole))]
        fn sub_role(&self) -> Option<Retained<NSAccessibilitySubrole>> {
            self.resolve(|node| ns_sub_role(node).map(|sub_role| sub_role.copy()))
                .flatten()
        }

        #[unsafe(method_id(accessibilityRoleDescription))]
        fn role_description(&self) -> Option<Retained<NSString>> {
            self.resolve(|node| {
                if let Some(role_description) = node.role_description() {
                    Some(NSString::from_str(role_description))
                } else if let Some(landmark) = rotor::landmark_role_description(node) {
                    Some(NSString::from_str(landmark))
                } else {
                    unsafe { msg_send![super(self), accessibilityRoleDescription] }
                }
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityIdentifier))]
        fn identifier(&self) -> Option<Retained<NSString>> {
            self.resolve(|node| {
                node.author_id().map(NSString::from_str)
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityTitle))]
        fn title(&self) -> Option<Retained<NSString>> {
            self.resolve(|node| {
                let wrapper = NodeWrapper(node);
                wrapper.title().map(|title| NSString::from_str(&title))
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityHelp))]
        fn description(&self) -> Option<Retained<NSString>> {
            self.resolve(|node| {
                let wrapper = NodeWrapper(node);
                wrapper.description().map(|description| NSString::from_str(&description))
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityPlaceholderValue))]
        fn placeholder(&self) -> Option<Retained<NSString>> {
            self.resolve(|node| {
                let wrapper = NodeWrapper(node);
                wrapper.placeholder().map(NSString::from_str)
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityValue))]
        fn value(&self) -> Option<Retained<NSObject>> {
            self.resolve(|node| {
                let wrapper = NodeWrapper(node);
                wrapper.value().map(|value| match value {
                    Value::Toggled(toggled) => {
                        let value = match toggled {
                            Toggled::False => 0,
                            Toggled::True => 1,
                            Toggled::Mixed => 2,
                        };
                        Retained::into_super(Retained::into_super(NSNumber::new_i32(value)))
                    }
                    Value::Number(value) => {
                        Retained::into_super(Retained::into_super(NSNumber::new_f64(value)))
                    }
                    Value::String(value) => {
                        Retained::into_super(NSString::from_str(&value))
                    }
                })
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityValueDescription))]
        fn value_description(&self) -> Option<Retained<NSString>> {
            self.resolve(|node| {
                let wrapper = NodeWrapper(node);
                wrapper.value_description().map(|value| NSString::from_str(&value))
            })
            .flatten()
        }

        #[unsafe(method(setAccessibilityValue:))]
        fn set_value(&self, value: &NSObject) {
            if let Some(string) = value.downcast_ref::<NSString>() {
                self.resolve_with_context(|node, tree, context| {
                    if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                        context.do_action(ActionRequest {
                            action: Action::SetValue,
                            target_tree,
                            target_node,
                            data: Some(ActionData::Value(string.to_string().into())),
                        });
                    }
                });
            } else if let Some(number) = value.downcast_ref::<NSNumber>() {
                self.resolve_with_context(|node, tree, context| {
                    if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                        context.do_action(ActionRequest {
                            action: Action::SetValue,
                            target_tree,
                            target_node,
                            data: Some(ActionData::NumericValue(number.doubleValue())),
                        });
                    }
                });
            }
        }

        #[unsafe(method_id(accessibilityMinValue))]
        fn min_value(&self) -> Option<Retained<NSNumber>> {
            self.resolve(|node| {
                node.min_numeric_value().map(NSNumber::new_f64)
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityMaxValue))]
        fn max_value(&self) -> Option<Retained<NSNumber>> {
            self.resolve(|node| {
                node.max_numeric_value().map(NSNumber::new_f64)
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityURL))]
        fn url(&self) -> Option<Retained<NSURL>> {
            self.resolve(|node| {
                node.supports_url().then(|| node.url()).flatten().and_then(|url| {
                    let ns_string = NSString::from_str(url);
                    NSURL::URLWithString(&ns_string)
                })
            })
            .flatten()
        }

        #[unsafe(method(accessibilityOrientation))]
        fn orientation(&self) -> NSAccessibilityOrientation {
            self.resolve(|node| {
                match node.orientation() {
                    Some(Orientation::Horizontal) => NSAccessibilityOrientation::Horizontal,
                    Some(Orientation::Vertical) => NSAccessibilityOrientation::Vertical,
                    None => NSAccessibilityOrientation::Unknown,
                }
            })
            .unwrap_or(NSAccessibilityOrientation::Unknown)
        }

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            self.resolve(|node| filter(node) == FilterResult::Include)
                .unwrap_or(false)
        }

        #[unsafe(method(isAccessibilityFocused))]
        fn is_focused(&self) -> bool {
            self.resolve(|node| {
                focus_in_view(node.tree_state).is_some_and(|focused| focused.id() == node.id())
            })
                .unwrap_or(false)
        }

        #[unsafe(method(isAccessibilityEnabled))]
        fn is_enabled(&self) -> bool {
            self.resolve(|node| !node.is_disabled()).unwrap_or(false)
        }

        #[unsafe(method(setAccessibilityFocused:))]
        fn set_focused(&self, focused: bool) {
            self.resolve_with_context(|node, tree, context| {
                if focused {
                    if node.is_focusable(&filter) {
                        if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                            context.do_action(ActionRequest {
                                action: Action::Focus,
                                target_tree,
                                target_node,
                                data: None,
                            });
                        }
                    }
                } else {
                    let root = tree.state().root();
                    if root.is_focusable(&filter) {
                        if let Some((target_node, target_tree)) = tree.state().locate_node(root.id()) {
                            context.do_action(ActionRequest {
                                action: Action::Focus,
                                target_tree,
                                target_node,
                                data: None,
                            });
                        }
                    }
                }
            });
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            self.resolve_with_context(|node, tree, context| {
                let clickable = node.is_clickable(&filter) && !node.is_disabled();
                if clickable {
                    if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                        context.do_action(ActionRequest {
                            action: Action::Click,
                            target_tree,
                            target_node,
                            data: None,
                        });
                    }
                }
                clickable
            })
            .unwrap_or(false)
        }

        #[unsafe(method(accessibilityPerformIncrement))]
        fn increment(&self) -> bool {
            self.resolve_with_context(|node, tree, context| {
                let supports_increment = node.supports_increment(&filter);
                if supports_increment {
                    if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                        context.do_action(ActionRequest {
                            action: Action::Increment,
                            target_tree,
                            target_node,
                            data: None,
                        });
                    }
                }
                supports_increment
            })
            .unwrap_or(false)
        }

        #[unsafe(method(accessibilityPerformDecrement))]
        fn decrement(&self) -> bool {
            self.resolve_with_context(|node, tree, context| {
                let supports_decrement = node.supports_decrement(&filter);
                if supports_decrement {
                    if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                        context.do_action(ActionRequest {
                            action: Action::Decrement,
                            target_tree,
                            target_node,
                            data: None,
                        });
                    }
                }
                supports_decrement
            })
            .unwrap_or(false)
        }

        #[unsafe(method(accessibilityNotifiesWhenDestroyed))]
        fn notifies_when_destroyed(&self) -> bool {
            true
        }

        #[unsafe(method(accessibilityNumberOfCharacters))]
        fn number_of_characters(&self) -> NSInteger {
            self.resolve(|node| {
                if node.supports_text_ranges() {
                    node.document_range().end().to_global_utf16_index() as _
                } else {
                    0
                }
            })
            .unwrap_or(0)
        }

        #[unsafe(method_id(accessibilitySelectedText))]
        fn selected_text(&self) -> Option<Retained<NSString>> {
            self.resolve(|node| {
                if node.supports_text_ranges() {
                    if let Some(range) = node.text_selection() {
                        let text = range.text();
                        return Some(NSString::from_str(&text));
                    }
                }
                None
            })
            .flatten()
        }

        #[unsafe(method(accessibilitySelectedTextRange))]
        fn selected_text_range(&self) -> NSRange {
            self.resolve(|node| {
                if node.supports_text_ranges() {
                    if let Some(range) = node.text_selection() {
                        return to_ns_range(&range);
                    }
                }
                NSRange::new(0, 0)
            })
            .unwrap_or_else(|| NSRange::new(0, 0))
        }

        // VoiceOver reads the previous word from this. All of the text, since AccessKit doesn't
        // say which part is scrolled into view.
        #[unsafe(method(accessibilityVisibleCharacterRange))]
        fn visible_character_range(&self) -> NSRange {
            self.resolve(|node| {
                if node.supports_text_ranges() {
                    to_ns_range(&node.document_range())
                } else {
                    NSRange::new(0, 0)
                }
            })
            .unwrap_or_else(|| NSRange::new(0, 0))
        }

        #[unsafe(method(accessibilityInsertionPointLineNumber))]
        fn insertion_point_line_number(&self) -> NSInteger {
            self.resolve(|node| {
                if node.supports_text_ranges() {
                    if let Some(pos) = node.text_selection_focus() {
                        return line_index(node, &pos) as _;
                    }
                }
                0
            })
            .unwrap_or(0)
        }

        #[unsafe(method(accessibilityRangeForLine:))]
        fn range_for_line(&self, line_index: NSInteger) -> NSRange {
            self.resolve(|node| {
                if node.supports_text_ranges() && line_index >= 0 {
                    if let Some(range) = node.line_range_from_index(line_index as _) {
                        return to_ns_range(&range);
                    }
                }
                NSRange::new(0, 0)
            })
            .unwrap_or_else(|| NSRange::new(0, 0))
        }

        #[unsafe(method(accessibilityRangeForPosition:))]
        fn range_for_position(&self, point: NSPoint) -> NSRange {
            self.resolve_with_context(|node, _, context| {
                let view = match context.view.load() {
                    Some(view) => view,
                    None => {
                        return NSRange::new(0, 0);
                    }
                };

                if node.supports_text_ranges() {
                    let Some(point) = from_ns_point(&view, node, point) else {
                        return NSRange::new(0, 0);
                    };
                    let pos = node.text_position_at_point(point);
                    return to_ns_range_for_character(&pos);
                }
                NSRange::new(0, 0)
            })
            .unwrap_or_else(|| NSRange::new(0, 0))
        }

        #[unsafe(method_id(accessibilityStringForRange:))]
        fn string_for_range(&self, range: NSRange) -> Option<Retained<NSString>> {
            self.resolve(|node| {
                if node.supports_text_ranges() {
                    if let Some(range) = from_ns_range(node, range) {
                        let text = range.text();
                        return Some(NSString::from_str(&text));
                    }
                }
                None
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityAttributedStringForRange:))]
        fn attributed_string_for_range(&self, range: NSRange) -> Option<Retained<NSAttributedString>> {
            self.resolve_with_context(|node, _, context| {
                if node.supports_text_ranges() {
                    if let Some(range) = from_ns_range(node, range) {
                        let text_node = *node;
                        let result = NSMutableAttributedString::new();
                        result.beginEditing();
                        range.traverse_text::<_, ()>(|node, text| {
                            let ns_text = NSString::from_str(text);
                            let attrs = NSMutableDictionary::<NSString, AnyObject>::new();
                            if let Some(link) = link_around(node, &text_node) {
                                attrs.insert(
                                    unsafe { NSAccessibilityLinkTextAttribute },
                                    &context.get_or_create_platform_node(link.id()),
                                );
                            }
                            if let Some(color) = node.background_color() {
                                attrs.insert(
                                    unsafe { NSAccessibilityBackgroundColorTextAttribute },
                                    &to_color_attribute(color)
                                );
                            }
                            if let Some(color) = node.foreground_color() {
                                attrs.insert(
                                    unsafe { NSAccessibilityForegroundColorTextAttribute },
                                    &to_color_attribute(color)
                                );
                            }
                            let font_attrs = NSMutableDictionary::<NSAccessibilityFontAttributeKey, AnyObject>::new();
                            if let Some(family) = node.font_family() {
                                font_attrs.insert(
                                    unsafe { NSAccessibilityFontFamilyKey },
                                    &NSString::from_str(family)
                                );
                            }
                            if let Some(size) = node.font_size() {
                                font_attrs.insert(
                                    unsafe { NSAccessibilityFontSizeKey },
                                    &NSNumber::new_f32(size)
                                );
                            }
                            if let Some(weight) = node.font_weight() {
                                if weight >= 700.0 {
                                    font_attrs.insert(
                                        ns_string!("AXFontBold"),
                                        &NSNumber::new_bool(true)
                                    );
                                }
                            }
                            if node.is_italic() {
                                font_attrs.insert(
                                    ns_string!("AXFontItalic"),
                                    &NSNumber::new_bool(true)
                                );
                            }
                            if !font_attrs.is_empty() {
                                attrs.insert(
                                    unsafe { NSAccessibilityFontTextAttribute },
                                    &font_attrs
                                );
                            }
                            if let Some(deco) = node.underline() {
                                attrs.insert(
                                    unsafe { NSAccessibilityUnderlineTextAttribute },
                                    &NSNumber::new_bool(true)
                                );
                                attrs.insert(
                                    unsafe { NSAccessibilityUnderlineColorTextAttribute },
                                    &to_color_attribute(deco.color)
                                );
                            }
                            if let Some(deco) = node.strikethrough() {
                                attrs.insert(
                                    unsafe { NSAccessibilityStrikethroughTextAttribute },
                                    &NSNumber::new_bool(true)
                                );
                                attrs.insert(
                                    unsafe { NSAccessibilityStrikethroughColorTextAttribute },
                                    &to_color_attribute(deco.color)
                                );
                            }
                            if is_spelling_error(node) {
                                attrs.insert(
                                    unsafe { NSAccessibilityMarkedMisspelledTextAttribute },
                                    &NSNumber::new_bool(true)
                                );
                            }
                            if let Some(language) = node.language() {
                                attrs.insert(
                                    unsafe { NSAccessibilityLanguageTextAttribute },
                                    &NSString::from_str(language)
                                );
                            }
                            if let Some(align) = node.text_align() {
                                let ns_align = match align {
                                    TextAlign::Left => NSTextAlignment::Left,
                                    TextAlign::Center => NSTextAlignment::Center,
                                    TextAlign::Right => NSTextAlignment::Right,
                                    TextAlign::Justify => NSTextAlignment::Justified,
                                };
                                attrs.insert(
                                    unsafe { NSAccessibilityTextAlignmentAttribute },
                                    &NSNumber::new_isize(ns_align.0)
                                );
                            }
                            let part = unsafe { NSAttributedString::new_with_attributes(&ns_text, &attrs) };
                            result.appendAttributedString(&part);
                            None
                        });
                        result.endEditing();
                        return Some(Retained::into_super(result));
                    }
                }
                None
            })
            .flatten()
        }

        #[unsafe(method(accessibilityFrameForRange:))]
        fn frame_for_range(&self, range: NSRange) -> NSRect {
            self.resolve_with_context(|node, _, context| {
                let view = match context.view.load() {
                    Some(view) => view,
                    None => {
                        return NSRect::ZERO;
                    }
                };

                if node.supports_text_ranges() {
                    if let Some(range) = from_ns_range(node, range) {
                        let rects = range.bounding_boxes();
                        if let Some(rect) =
                            rects.into_iter().reduce(|rect1, rect2| rect1.union(rect2))
                        {
                            return to_ns_rect(&view, rect);
                        }
                    }
                }
                NSRect::ZERO
            })
            .unwrap_or(NSRect::ZERO)
        }

        #[unsafe(method(accessibilityLineForIndex:))]
        fn line_for_index(&self, index: NSInteger) -> NSInteger {
            self.resolve(|node| {
                if node.supports_text_ranges() && index >= 0 {
                    if let Some(pos) = node.text_position_from_global_utf16_index(index as _) {
                        return line_index(node, &pos) as _;
                    }
                }
                0
            })
            .unwrap_or(0)
        }

        #[unsafe(method(accessibilityRangeForIndex:))]
        fn range_for_index(&self, index: NSInteger) -> NSRange {
            self.resolve(|node| {
                if node.supports_text_ranges() && index >= 0 {
                    if let Some(pos) = node.text_position_from_global_utf16_index(index as _) {
                        return to_ns_range_for_character(&pos);
                    }
                }
                NSRange::new(0, 0)
            })
            .unwrap_or_else(|| NSRange::new(0, 0))
        }

        #[unsafe(method(accessibilityStyleRangeForIndex:))]
        fn style_range_for_index(&self, index: NSInteger) -> NSRange {
            self.resolve(|node| {
                if node.supports_text_ranges() && index >= 0 {
                    if let Some(pos) = node.text_position_from_global_utf16_index(index as _) {
                        let start = if pos.is_format_start() {
                            pos
                        } else {
                            pos.backward_to_format_start()
                        };
                        let mut range = start.to_degenerate_range();
                        range.set_end(pos.forward_to_format_end());
                        return to_ns_range(&range);
                    }
                }
                NSRange::new(0, 0)
            })
            .unwrap_or_else(|| NSRange::new(0, 0))
        }

        // Dictation and text expansion insert text this way.
        #[unsafe(method(setAccessibilitySelectedText:))]
        fn set_selected_text(&self, text: &NSString) {
            self.resolve_with_context(|node, tree, context| {
                if !can_replace_selected_text(node) {
                    return;
                }
                if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                    context.do_action(ActionRequest {
                        action: Action::ReplaceSelectedText,
                        target_tree,
                        target_node,
                        data: Some(ActionData::Value(text.to_string().into())),
                    });
                }
            });
        }

        #[unsafe(method(setAccessibilitySelectedTextRange:))]
        fn set_selected_text_range(&self, range: NSRange) {
            self.resolve_with_context(|node, tree, context| {
                if node.supports_text_ranges() {
                    if let Some(range) = from_ns_range(node, range) {
                        if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                            context.do_action(ActionRequest {
                                action: Action::SetTextSelection,
                                target_tree,
                                target_node,
                                data: Some(ActionData::SetTextSelection(range.to_text_selection())),
                            });
                        }
                    }
                }
            });
        }

        #[unsafe(method(isAccessibilityRequired))]
        fn is_required(&self) -> bool {
            self.resolve(|node| node.is_required())
                .unwrap_or(false)
        }

        #[unsafe(method(isAccessibilitySelected))]
        fn is_selected(&self) -> bool {
            self.resolve(|node| {
                let wrapper = NodeWrapper(node);
                wrapper.is_item_like()
                    && node.is_selectable()
                    && node.is_selected().unwrap_or(false)
            })
            .unwrap_or(false)
        }

        #[unsafe(method(setAccessibilitySelected:))]
        fn set_selected(&self, selected: bool) {
            self.resolve_with_context(|node, tree, context| {
                let wrapper = NodeWrapper(node);
                if !node.is_clickable(&filter)
                    || !wrapper.is_item_like()
                    || !node.is_selectable()
                {
                    return;
                }
                if node.is_selected() == Some(selected) {
                    return;
                }
                if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                    context.do_action(ActionRequest {
                        action: Action::Click,
                        target_tree,
                        target_node,
                        data: None,
                    });
                }
            });
        }

        #[unsafe(method_id(accessibilityAttributeValue:))]
        fn accessibility_attribute_value(&self, attr: &NSString) -> Option<Retained<NSString>> {
            self.resolve(|node| {
                if attr == ns_string!("AXBrailleLabel") && node.has_braille_label() {
                    return Some(NSString::from_str(node.braille_label().unwrap()))
                } else if attr == ns_string!("AXBrailleRoleDescription") && node.has_braille_role_description() {
                    return Some(NSString::from_str(node.braille_role_description().unwrap()))
                } else if attr == ns_string!("AXDOMIdentifier") && node.has_html_id() {
                    return Some(NSString::from_str(node.html_id().unwrap()))
                } else if attr == ns_string!("AXKeyShortcutsValue") {
                    return node.data().keyboard_shortcut()
                        .map(|shortcut| NSString::from_str(&platform_shortcut(shortcut)));
                } else if attr == ns_string!("AXMenuItemMarkChar") {
                    return menu_item_mark(node).map(|mark| mark.copy());
                } else if attr == ns_string!("AXLanguage") {
                    return node.language().map(NSString::from_str);
                } else if attr == ns_string!("AXDescription") {
                    return NodeWrapper(node)
                        .ax_description()
                        .map(|description| NSString::from_str(&description));
                } else if attr == ns_string!("AXInvalid") {
                    if let Some(invalid) = node.data().invalid() {
                        return Some(NSString::from_str(match invalid {
                            Invalid::True => "true",
                            Invalid::Grammar => "grammar",
                            Invalid::Spelling => "spelling",
                        }))
                    }
                }

                None
            })
            .flatten()
        }

        // The attributes above that only the legacy protocol knows. Assistive technologies read
        // the names first, so an attribute missing from them is never asked for.
        #[unsafe(method_id(accessibilityAttributeNames))]
        fn accessibility_attribute_names(&self) -> Retained<NSArray<NSString>> {
            let mut result = vec![];
            self.resolve(|node| {
                if node.has_braille_label() {
                    result.push(ns_string!("AXBrailleLabel").copy());
                }
                if node.has_braille_role_description() {
                    result.push(ns_string!("AXBrailleRoleDescription").copy());
                }
                if node.has_html_id() {
                    result.push(ns_string!("AXDOMIdentifier").copy());
                }
                if node.data().invalid().is_some() {
                    result.push(ns_string!("AXInvalid").copy());
                }
                if node.data().keyboard_shortcut().is_some() {
                    result.push(ns_string!("AXKeyShortcutsValue").copy());
                }
                if menu_item_mark(node).is_some() {
                    result.push(ns_string!("AXMenuItemMarkChar").copy());
                }
                if node.language().is_some() {
                    result.push(ns_string!("AXLanguage").copy());
                }
                if NodeWrapper(node).ax_description().is_some() {
                    result.push(ns_string!("AXDescription").copy());
                }
            });
            NSArray::from_retained_slice(&result)
        }

        // Searches in web content (nexaccess-macos).

        #[unsafe(method_id(accessibilityParameterizedAttributeNames))]
        fn parameterized_attribute_names(&self) -> Retained<NSArray<NSString>> {
            let names: Option<Retained<NSArray<NSString>>> =
                unsafe { msg_send![super(self), accessibilityParameterizedAttributeNames] };
            let mut names = names.map(|names| names.to_vec()).unwrap_or_default();
            if self.is_web_area() {
                names.push(ns_string!(ELEMENTS_FOR_SEARCH).copy());
                names.push(ns_string!(ELEMENT_COUNT_FOR_SEARCH).copy());
            }
            NSArray::from_retained_slice(&names)
        }

        #[unsafe(method_id(accessibilityAttributeValue:forParameter:))]
        fn parameterized_attribute_value(
            &self,
            attr: &NSString,
            parameter: Option<&AnyObject>,
        ) -> Option<Retained<AnyObject>> {
            if attr == ns_string!(ELEMENTS_FOR_SEARCH) {
                let elements = self.search(parameter, |context, found| {
                    let found = found
                        .into_iter()
                        .map(|id| context.get_or_create_platform_node(id))
                        .collect::<Vec<_>>();
                    NSArray::from_retained_slice(&found)
                });
                elements.map(|elements| Retained::into_super(Retained::into_super(elements)))
            } else if attr == ns_string!(ELEMENT_COUNT_FOR_SEARCH) {
                let count = self.search(parameter, |_, found| NSNumber::new_usize(found.len()));
                count.map(|count| {
                    Retained::into_super(Retained::into_super(Retained::into_super(count)))
                })
            } else {
                unsafe {
                    msg_send![super(self), accessibilityAttributeValue: attr, forParameter: parameter]
                }
            }
        }

        #[unsafe(method_id(accessibilityRows))]
        fn rows(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            self.resolve_with_context(|node, _, context| {
                if table::is_table(node.role()) {
                    return Some(context.platform_nodes(table::rows(node)));
                }
                if outline::is_outline(node.role()) {
                    return Some(context.platform_nodes(outline::rows(node)));
                }
                let wrapper = NodeWrapper(node);
                if !wrapper.is_container_with_selectable_children() {
                    return None;
                }
                let platform_nodes = items(node)
                    .map(|child| context.get_or_create_platform_node(child.id()))
                    .collect::<Vec<Retained<PlatformNode>>>();
                Some(NSArray::from_retained_slice(&platform_nodes))
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilitySelectedRows))]
        fn selected_rows(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            self.resolve_with_context(|node, _, context| {
                if outline::is_outline(node.role()) {
                    return Some(context.platform_nodes(
                        outline::rows(node)
                            .into_iter()
                            .filter(|row| row.is_selected() == Some(true)),
                    ));
                }
                let wrapper = NodeWrapper(node);
                if !wrapper.is_container_with_selectable_children() {
                    return None;
                }
                let platform_nodes = items(node)
                    .filter(|item| item.is_selected() == Some(true))
                    .map(|child| context.get_or_create_platform_node(child.id()))
                    .collect::<Vec<Retained<PlatformNode>>>();
                Some(NSArray::from_retained_slice(&platform_nodes))
            })
            .flatten()
        }

        #[unsafe(method(accessibilityPerformPick))]
        fn pick(&self) -> bool {
            self.resolve_with_context(|node, tree, context| {
                let wrapper = NodeWrapper(node);
                let selectable = node.is_clickable(&filter)
                    && wrapper.is_item_like()
                    && node.is_selectable();
                if selectable {
                    if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                        context.do_action(ActionRequest {
                            action: Action::Click,
                            target_tree,
                            target_node,
                            data: None,
                        });
                    }
                }
                selectable
            })
            .unwrap_or(false)
        }

        #[unsafe(method_id(accessibilityLinkedUIElements))]
        fn linked_ui_elements(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            self.resolve_with_context(|node, _, context| {
                let platform_nodes: Vec<Retained<PlatformNode>> = controls(node)
                    .into_iter()
                    .filter(|controlled| filter(controlled) == FilterResult::Include)
                    .map(|controlled| context.get_or_create_platform_node(controlled.id()))
                    .collect();
                if platform_nodes.is_empty() {
                    None
                } else {
                    Some(NSArray::from_retained_slice(&platform_nodes))
                }
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityTabs))]
        fn tabs(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            self.resolve_with_context(|node, _, context| {
                if node.role() != Role::TabList {
                    return None;
                }
                let platform_nodes = node
                    .filtered_children(filter)
                    .filter(|child| child.role() == Role::Tab)
                    .map(|tab| context.get_or_create_platform_node(tab.id()))
                    .collect::<Vec<Retained<PlatformNode>>>();
                Some(NSArray::from_retained_slice(&platform_nodes))
            })
            .flatten()
        }

        // Tables (nexaccess-macos).

        #[unsafe(method(accessibilityRowCount))]
        fn row_count(&self) -> NSInteger {
            self.resolve(|node| {
                if table::is_table(node.role()) { table::row_count(node) as NSInteger } else { 0 }
            })
            .unwrap_or(0)
        }

        #[unsafe(method(accessibilityColumnCount))]
        fn column_count(&self) -> NSInteger {
            self.resolve(|node| {
                if table::is_table(node.role()) { table::column_count(node) as NSInteger } else { 0 }
            })
            .unwrap_or(0)
        }

        #[unsafe(method_id(accessibilityColumnHeaderUIElements))]
        fn column_headers(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            self.table_headers(Role::ColumnHeader)
        }

        #[unsafe(method_id(accessibilityColumns))]
        fn columns(&self) -> Option<Retained<NSArray<PlatformColumn>>> {
            self.resolve_with_context(|node, _, context| {
                table::is_table(node.role()).then(|| column::columns(context, node))
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityVisibleColumns))]
        fn visible_columns(&self) -> Option<Retained<NSArray<PlatformColumn>>> {
            self.resolve_with_context(|node, _, context| {
                table::is_table(node.role()).then(|| column::columns(context, node))
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityRowHeaderUIElements))]
        fn row_headers(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            self.table_headers(Role::RowHeader)
        }

        #[unsafe(method_id(accessibilityVisibleCells))]
        fn visible_cells(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            self.resolve_with_context(|node, _, context| {
                table::is_table(node.role())
                    .then(|| context.platform_nodes(table::all_cells(node)))
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityCellForColumn:row:))]
        fn cell_for_column_row(&self, column: NSInteger, row: NSInteger) -> Option<Retained<PlatformNode>> {
            self.resolve_with_context(|node, _, context| {
                if !table::is_table(node.role()) || column < 0 || row < 0 {
                    return None;
                }
                table::cell_at(node, column as usize, row as usize)
                    .map(|cell| context.get_or_create_platform_node(cell.id()))
            })
            .flatten()
        }

        #[unsafe(method(accessibilityRowIndexRange))]
        fn row_index_range(&self) -> NSRange {
            self.resolve(|node| {
                table::is_cell(node.role())
                    .then(|| table::cell_row_range(node))
                    .flatten()
                    .map(|(start, len)| NSRange::new(start, len))
            })
            .flatten()
            .unwrap_or_else(|| NSRange::new(0, 0))
        }

        #[unsafe(method(accessibilityColumnIndexRange))]
        fn column_index_range(&self) -> NSRange {
            self.resolve(|node| {
                table::is_cell(node.role())
                    .then(|| table::cell_column_range(node))
                    .flatten()
                    .map(|(start, len)| NSRange::new(start, len))
            })
            .flatten()
            .unwrap_or_else(|| NSRange::new(0, 0))
        }

        #[unsafe(method(accessibilityIndex))]
        fn index(&self) -> NSInteger {
            self.resolve(|node| {
                table::is_row(node.role())
                    .then(|| table::row_index(node))
                    .flatten()
                    .map_or(0, |index| index as NSInteger)
            })
            .unwrap_or(0)
        }

        // Expanding and collapsing (nexaccess-macos).

        #[unsafe(method(isAccessibilityExpanded))]
        fn is_expanded(&self) -> bool {
            self.resolve(|node| node.data().is_expanded() == Some(true))
                .unwrap_or(false)
        }

        #[unsafe(method(setAccessibilityExpanded:))]
        fn set_expanded(&self, expanded: bool) {
            self.do_expand_collapse(expanded);
        }

        #[unsafe(method(isAccessibilityDisclosed))]
        fn is_disclosed(&self) -> bool {
            self.resolve(|node| node.data().is_expanded() == Some(true))
                .unwrap_or(false)
        }

        #[unsafe(method(setAccessibilityDisclosed:))]
        fn set_disclosed(&self, disclosed: bool) {
            self.do_expand_collapse(disclosed);
        }

        #[unsafe(method(accessibilityDisclosureLevel))]
        fn disclosure_level(&self) -> NSInteger {
            // Both AccessKit and NSAccessibility count these levels from 0.
            self.resolve(|node| node.level().map_or(0, |level| level as NSInteger))
                .unwrap_or(0)
        }

        #[unsafe(method_id(accessibilityDisclosedRows))]
        fn disclosed_rows(&self) -> Option<Retained<NSArray<PlatformNode>>> {
            self.resolve_with_context(|node, _, context| {
                outline::is_outline_row(node.role())
                    .then(|| context.platform_nodes(outline::disclosed_rows(node)))
            })
            .flatten()
        }

        #[unsafe(method_id(accessibilityDisclosedByRow))]
        fn disclosed_by_row(&self) -> Option<Retained<PlatformNode>> {
            self.resolve_with_context(|node, _, context| {
                if !outline::is_outline_row(node.role()) {
                    return None;
                }
                outline::disclosed_by(node).map(|row| context.get_or_create_platform_node(row.id()))
            })
            .flatten()
        }

        // Custom actions (nexaccess-macos).

        #[unsafe(method_id(accessibilityCustomActions))]
        fn custom_actions(&self) -> Option<Retained<NSArray<NSAccessibilityCustomAction>>> {
            self.resolve(|node| {
                if !node.supports_action(Action::CustomAction, &filter) {
                    return None;
                }
                let actions = node.data().custom_actions();
                if actions.is_empty() {
                    return None;
                }
                let ns_actions = actions
                    .iter()
                    .map(|action| unsafe {
                        NSAccessibilityCustomAction::initWithName_target_selector(
                            NSAccessibilityCustomAction::alloc(),
                            &NSString::from_str(&action.description),
                            ProtocolObject::from_ref(self),
                            sel!(nexaccessPerformCustomAction:),
                        )
                    })
                    .collect::<Vec<_>>();
                Some(NSArray::from_retained_slice(&ns_actions))
            })
            .flatten()
        }

        #[unsafe(method(nexaccessPerformCustomAction:))]
        fn perform_custom_action(&self, ns_action: &NSAccessibilityCustomAction) -> bool {
            let name = ns_action.name().to_string();
            self.resolve_with_context(|node, tree, context| {
                if !node.supports_action(Action::CustomAction, &filter) {
                    return false;
                }
                // Actions are told apart by their description, which is what VoiceOver shows.
                let Some(action) = node
                    .data()
                    .custom_actions()
                    .iter()
                    .find(|action| action.description == name)
                else {
                    return false;
                };
                let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) else {
                    return false;
                };
                context.do_action(ActionRequest {
                    action: Action::CustomAction,
                    target_tree,
                    target_node,
                    data: Some(ActionData::CustomAction(action.id)),
                });
                true
            })
            .unwrap_or(false)
        }

        // Custom rotors (nexaccess-macos).

        #[unsafe(method_id(accessibilityCustomRotors))]
        fn custom_rotors(&self) -> Retained<NSArray<NSAccessibilityCustomRotor>> {
            let kinds = self
                .resolve(|node| {
                    if !node.is_root() {
                        return Vec::new();
                    }
                    rotor::RotorKind::ALL
                        .into_iter()
                        .filter(|kind| rotor::has_items(node, *kind))
                        .collect()
                })
                .unwrap_or_default();
            let delegate = ProtocolObject::from_ref(self);
            let rotors = kinds
                .into_iter()
                .map(|kind| {
                    let alloc = NSAccessibilityCustomRotor::alloc();
                    match kind {
                        rotor::RotorKind::Headings => {
                            NSAccessibilityCustomRotor::initWithRotorType_itemSearchDelegate(
                                alloc,
                                NSAccessibilityCustomRotorType::Heading,
                                delegate,
                            )
                        }
                        rotor::RotorKind::Links => {
                            NSAccessibilityCustomRotor::initWithRotorType_itemSearchDelegate(
                                alloc,
                                NSAccessibilityCustomRotorType::Link,
                                delegate,
                            )
                        }
                        rotor::RotorKind::Landmarks => {
                            NSAccessibilityCustomRotor::initWithRotorType_itemSearchDelegate(
                                alloc,
                                NSAccessibilityCustomRotorType::Landmark,
                                delegate,
                            )
                        }
                        rotor::RotorKind::FormControls => {
                            NSAccessibilityCustomRotor::initWithLabel_itemSearchDelegate(
                                alloc,
                                &NSString::from_str(rotor::FORM_CONTROLS_LABEL),
                                delegate,
                            )
                        }
                    }
                })
                .collect::<Vec<_>>();
            NSArray::from_retained_slice(&rotors)
        }

        // Relations (nexaccess-macos).

        #[unsafe(method_id(accessibilityTitleUIElement))]
        fn title_ui_element(&self) -> Option<Retained<AnyObject>> {
            self.resolve_with_context(|node, _, context| {
                let mut labels = labelled_by(node)
                    .into_iter()
                    .filter(|label| filter(label) == FilterResult::Include);
                let label = labels.next()?;
                if labels.next().is_some() {
                    // With more than one label the title is the joined text, and no single
                    // element is the title.
                    return None;
                }
                Some(Retained::into_super(Retained::into_super(Retained::into_super(
                    context.get_or_create_platform_node(label.id()),
                ))))
            })
            .flatten()
        }

        #[unsafe(method(isAccessibilityModal))]
        fn is_modal(&self) -> bool {
            self.resolve(|node| node.is_modal())
                .unwrap_or(false)
        }

        // We discovered through experimentation that when mixing the newer
        // NSAccessibility protocols with the older informal protocol,
        // the platform uses both protocols to discover which actions are
        // available and then perform actions. That means our implementation
        // of the legacy methods below only needs to cover actions not already
        // handled by the newer methods.

        #[unsafe(method_id(accessibilityActionNames))]
        fn action_names(&self) -> Retained<NSArray<NSString>> {
            let mut result = vec![];
            self.resolve(|node| {
                if node.supports_action(Action::ScrollIntoView, &filter) {
                    result.push(ns_string!(SCROLL_TO_VISIBLE_ACTION).copy());
                }
            });
            NSArray::from_retained_slice(&result)
        }

        #[unsafe(method(accessibilityPerformAction:))]
        fn perform_action(&self, action: &NSString) {
            self.resolve_with_context(|node, tree, context| {
                if action == ns_string!(SCROLL_TO_VISIBLE_ACTION) {
                    if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                        context.do_action(ActionRequest {
                            action: Action::ScrollIntoView,
                            target_tree,
                            target_node,
                            data: None,
                        });
                    }
                }
            });
        }

        // AppKit doesn't ask `isAccessibilitySelectorAllowed:` about these, so without this every
        // element would have text and a value that can be set.
        #[unsafe(method(respondsToSelector:))]
        fn responds_to_selector(&self, selector: Sel) -> bool {
            if is_text_selector(selector)
                || selector == sel!(setAccessibilitySelectedText:)
                || selector == sel!(setAccessibilityValue:)
            {
                unsafe { msg_send![self, isAccessibilitySelectorAllowed: selector] }
            } else {
                unsafe { msg_send![super(self), respondsToSelector: selector] }
            }
        }

        #[unsafe(method(isAccessibilitySelectorAllowed:))]
        fn is_selector_allowed(&self, selector: Sel) -> bool {
            self.resolve(|node| {
                if selector == sel!(setAccessibilityFocused:) {
                    return node.is_focusable(&filter);
                }
                if selector == sel!(accessibilityPerformPress) {
                    return node.is_clickable(&filter) || is_dimmed_control(node);
                }
                if selector == sel!(accessibilityPerformIncrement) {
                    return node.supports_increment(&filter);
                }
                if selector == sel!(accessibilityPerformDecrement) {
                    return node.supports_decrement(&filter);
                }
                if is_text_selector(selector) {
                    return node.supports_text_ranges();
                }
                if selector == sel!(setAccessibilitySelectedText:) {
                    return can_replace_selected_text(node);
                }
                if selector == sel!(accessibilityValueDescription) {
                    return NodeWrapper(node).value_description().is_some();
                }
                if selector == sel!(setAccessibilityValue:) {
                    return (node.supports_text_ranges() && !node.is_read_only()) || node.supports_action(Action::SetValue, &filter);
                }
                if selector == sel!(isAccessibilitySelected) {
                    let wrapper = NodeWrapper(node);
                    return wrapper.is_item_like();
                }
                if (selector == sel!(accessibilityRows) && table::is_table(node.role()))
                    || ((selector == sel!(accessibilityRows)
                        || selector == sel!(accessibilitySelectedRows))
                        && outline::is_outline(node.role()))
                {
                    return true;
                }
                if selector == sel!(accessibilityDisclosedRows)
                    || selector == sel!(accessibilityDisclosedByRow)
                {
                    return outline::is_outline_row(node.role()) && outline::in_outline(node);
                }
                if selector == sel!(accessibilityRows)
                    || selector == sel!(accessibilitySelectedRows)
                {
                    let wrapper = NodeWrapper(node);
                    return wrapper.is_container_with_selectable_children()
                }
                if selector == sel!(accessibilityRowCount)
                    || selector == sel!(accessibilityColumnCount)
                    || selector == sel!(accessibilityColumnHeaderUIElements)
                    || selector == sel!(accessibilityRowHeaderUIElements)
                    || selector == sel!(accessibilityVisibleCells)
                    || selector == sel!(accessibilityCellForColumn:row:)
                    || selector == sel!(accessibilityColumns)
                    || selector == sel!(accessibilityVisibleColumns)
                {
                    return table::is_table(node.role());
                }
                if selector == sel!(accessibilityRowIndexRange)
                    || selector == sel!(accessibilityColumnIndexRange)
                {
                    return table::is_cell(node.role()) && table::containing_table(node).is_some();
                }
                if selector == sel!(accessibilityIndex) {
                    return table::is_row(node.role()) && table::containing_table(node).is_some();
                }
                if selector == sel!(isAccessibilityExpanded) {
                    return node.data().is_expanded().is_some();
                }
                if selector == sel!(setAccessibilityExpanded:) {
                    return node.supports_action(Action::Expand, &filter)
                        || node.supports_action(Action::Collapse, &filter);
                }
                if selector == sel!(isAccessibilityDisclosed)
                    || selector == sel!(setAccessibilityDisclosed:)
                    || selector == sel!(accessibilityDisclosureLevel)
                {
                    return node.role() == Role::TreeItem
                        || (node.role() == Role::Row
                            && table::containing_table(node)
                                .is_some_and(|table| table.role() == Role::TreeGrid));
                }
                if selector == sel!(accessibilityCustomActions) {
                    return node.supports_action(Action::CustomAction, &filter)
                        && !node.data().custom_actions().is_empty();
                }
                if selector == sel!(accessibilityCustomRotors) {
                    return node.is_root()
                        && rotor::RotorKind::ALL
                            .into_iter()
                            .any(|kind| rotor::has_items(node, kind));
                }
                if selector == sel!(accessibilityTitleUIElement) {
                    let mut labels = labelled_by(node)
                        .into_iter()
                        .filter(|label| filter(label) == FilterResult::Include);
                    return labels.next().is_some() && labels.next().is_none();
                }
                if selector == sel!(setAccessibilitySelected:)
                    || selector == sel!(accessibilityPerformPick)
                {
                    let wrapper = NodeWrapper(node);
                    return node.is_clickable(&filter)
                        && wrapper.is_item_like()
                        && node.is_selectable();
                }
                if selector == sel!(accessibilityTabs) {
                    return node.role() == Role::TabList;
                }
                if selector == sel!(isAccessibilityModal) {
                    return node.is_dialog();
                }
                if selector == sel!(accessibilityAttributeValue:)
                    || selector == sel!(accessibilityAttributeNames)
                {
                    return node.has_braille_label()
                        || node.has_braille_role_description()
                        || node.has_html_id()
                        || node.data().invalid().is_some()
                        || node.data().keyboard_shortcut().is_some()
                        || menu_item_mark(node).is_some()
                        || node.language().is_some()
                        || NodeWrapper(node).ax_description().is_some()
                }
                if selector == sel!(accessibilityParameterizedAttributeNames)
                    || selector == sel!(accessibilityAttributeValue:forParameter:)
                {
                    return node.role() == Role::RootWebArea;
                }
                if selector == sel!(accessibilityURL) {
                    return node.supports_url();
                }
                selector == sel!(accessibilityParent)
                    || selector == sel!(accessibilityChildren)
                    || selector == sel!(accessibilityChildrenInNavigationOrder)
                    || selector == sel!(accessibilitySelectedChildren)
                    || selector == sel!(accessibilityFrame)
                    || selector == sel!(accessibilityRole)
                    || selector == sel!(accessibilitySubrole)
                    || selector == sel!(isAccessibilityEnabled)
                    || selector == sel!(accessibilityWindow)
                    || selector == sel!(accessibilityTopLevelUIElement)
                    || selector == sel!(accessibilityLinkedUIElements)
                    || selector == sel!(accessibilityRoleDescription)
                    || selector == sel!(accessibilityIdentifier)
                    || selector == sel!(accessibilityTitle)
                    || selector == sel!(accessibilityHelp)
                    || selector == sel!(accessibilityPlaceholderValue)
                    || selector == sel!(accessibilityValue)
                    || selector == sel!(accessibilityMinValue)
                    || selector == sel!(accessibilityMaxValue)
                    || selector == sel!(isAccessibilityRequired)
                    || selector == sel!(accessibilityOrientation)
                    || selector == sel!(isAccessibilityElement)
                    || selector == sel!(isAccessibilityFocused)
                    || selector == sel!(accessibilityNotifiesWhenDestroyed)
                    || selector == sel!(isAccessibilitySelectorAllowed:)
                    || selector == sel!(accessibilityActionNames)
                    || selector == sel!(accessibilityPerformAction:)
            })
            .unwrap_or(false)
        }
    }

    unsafe impl NSObjectProtocol for PlatformNode {}

    // The search delegate of the custom rotors of the root (nexaccess-macos).
    unsafe impl NSAccessibilityCustomRotorItemSearchDelegate for PlatformNode {
        #[unsafe(method_id(rotor:resultForSearchParameters:))]
        fn rotor_result(
            &self,
            ns_rotor: &NSAccessibilityCustomRotor,
            parameters: &NSAccessibilityCustomRotorSearchParameters,
        ) -> Option<Retained<NSAccessibilityCustomRotorItemResult>> {
            self.rotor_search(ns_rotor, parameters)
        }
    }
);

impl PlatformNode {
    pub(crate) fn new(context: Weak<Context>, node_id: FullNodeId) -> Retained<Self> {
        let this = Self::alloc().set_ivars(PlatformNodeIvars { context, node_id });

        unsafe { msg_send![super(this), init] }
    }

    fn resolve_with_context<F, T>(&self, f: F) -> Option<T>
    where
        F: FnOnce(&NodeRef, &Tree, &Rc<Context>) -> T,
    {
        let context = self.ivars().context.upgrade()?;
        let tree = context.tree.borrow();
        let state = tree.state();
        let node = state.node_by_id(self.ivars().node_id)?;
        Some(f(&node, &tree, &context))
    }

    fn resolve<F, T>(&self, f: F) -> Option<T>
    where
        F: FnOnce(&NodeRef) -> T,
    {
        self.resolve_with_context(|node, _, _| f(node))
    }

    fn rotor_search(
        &self,
        ns_rotor: &NSAccessibilityCustomRotor,
        parameters: &NSAccessibilityCustomRotorSearchParameters,
    ) -> Option<Retained<NSAccessibilityCustomRotorItemResult>> {
        let kind = {
            let rotor_type = ns_rotor.r#type();
            if rotor_type == NSAccessibilityCustomRotorType::Heading {
                rotor::RotorKind::Headings
            } else if rotor_type == NSAccessibilityCustomRotorType::Link {
                rotor::RotorKind::Links
            } else if rotor_type == NSAccessibilityCustomRotorType::Landmark {
                rotor::RotorKind::Landmarks
            } else if ns_rotor.label().to_string() == rotor::FORM_CONTROLS_LABEL {
                rotor::RotorKind::FormControls
            } else {
                return None;
            }
        };
        let current = parameters
            .currentItem()
            .and_then(|item| item.targetElement())
            .and_then(|target| {
                let object: &AnyObject =
                    unsafe { &*(Retained::as_ptr(&target) as *const AnyObject) };
                self.node_id_in_same_window(object)
            });
        let forward =
            parameters.searchDirection() == NSAccessibilityCustomRotorSearchDirection::Next;
        let filter_text = parameters.filterString().to_string();
        let target = self.resolve_with_context(|_, tree, context| {
            let root = tree.state().root();
            rotor::search(&root, kind, current, forward, &filter_text)
                .map(|id| context.get_or_create_platform_node(id))
        })??;
        let result: Retained<NSAccessibilityCustomRotorItemResult> = unsafe {
            msg_send![
                NSAccessibilityCustomRotorItemResult::alloc(),
                initWithTargetElement: &*target
            ]
        };
        Some(result)
    }

    fn is_web_area(&self) -> bool {
        self.resolve(|node| node.role() == Role::RootWebArea)
            .unwrap_or(false)
    }

    /// The node of `object`, if it is one of the same window. A node of another window is not a place
    /// in this one.
    fn node_id_in_same_window(&self, object: &AnyObject) -> Option<FullNodeId> {
        let node = object.downcast_ref::<PlatformNode>()?;
        Weak::ptr_eq(&node.ivars().context, &self.ivars().context).then_some(node.ivars().node_id)
    }

    /// What `f` makes of the results of the search that `parameters` ask for, in a web area.
    fn search<T>(
        &self,
        parameters: Option<&AnyObject>,
        f: impl FnOnce(&Rc<Context>, Vec<FullNodeId>) -> T,
    ) -> Option<T> {
        if !self.is_web_area() {
            return None;
        }
        let search = self.search_from(parameters?.downcast_ref::<NSDictionary>()?);
        self.resolve_with_context(|node, _, context| f(context, search.run(node)))
    }

    /// The search that `parameters` ask for. `AXVisibleOnly` needs nothing here: what is hidden or
    /// clipped away is filtered out already.
    fn search_from(&self, parameters: &NSDictionary) -> Search {
        let get = |key: &NSString| parameters.objectForKey(key);
        let string = |key| Some(get(key)?.downcast_ref::<NSString>()?.to_string());
        let keys = get(ns_string!("AXSearchKey"))
            .map(|keys| {
                if let Some(keys) = keys.downcast_ref::<NSArray>() {
                    keys.to_vec()
                        .iter()
                        .filter_map(|key| Some(key.downcast_ref::<NSString>()?.to_string()))
                        .collect()
                } else {
                    let key = keys.downcast_ref::<NSString>();
                    key.map(|key| key.to_string()).into_iter().collect()
                }
            })
            .unwrap_or_default();
        Search {
            keys,
            start: get(ns_string!("AXStartElement"))
                .and_then(|start| self.node_id_in_same_window(&start)),
            forward: string(ns_string!("AXDirection"))
                .is_none_or(|direction| direction == "AXDirectionNext"),
            // -1 means no limit.
            limit: get(ns_string!("AXResultsLimit"))
                .and_then(|limit| Some(limit.downcast_ref::<NSNumber>()?.as_isize()))
                .and_then(|limit| limit.try_into().ok()),
            children_only: get(ns_string!("AXImmediateDescendantsOnly"))
                .and_then(|only| Some(only.downcast_ref::<NSNumber>()?.as_bool()))
                .unwrap_or(false),
            text: string(ns_string!("AXSearchText")).unwrap_or_default(),
        }
    }

    fn table_headers(&self, role: Role) -> Option<Retained<NSArray<PlatformNode>>> {
        self.resolve_with_context(|node, _, context| {
            table::is_table(node.role()).then(|| context.platform_nodes(table::headers(node, role)))
        })
        .flatten()
    }

    fn do_expand_collapse(&self, expand: bool) {
        let action = if expand {
            Action::Expand
        } else {
            Action::Collapse
        };
        self.resolve_with_context(|node, tree, context| {
            if node.data().is_expanded() == Some(expand) || !node.supports_action(action, &filter) {
                return;
            }
            if let Some((target_node, target_tree)) = tree.state().locate_node(node.id()) {
                context.do_action(ActionRequest {
                    action,
                    target_tree,
                    target_node,
                    data: None,
                });
            }
        });
    }

    fn children_internal(&self) -> Option<Retained<NSArray<PlatformNode>>> {
        self.resolve_with_context(|node, _, context| {
            let platform_nodes = node
                .filtered_children(filter)
                .map(|child| context.get_or_create_platform_node(child.id()))
                .collect::<Vec<Retained<PlatformNode>>>();
            NSArray::from_retained_slice(&platform_nodes)
        })
    }
}
