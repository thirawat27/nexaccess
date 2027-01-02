// Copyright 2027 The nexaccess contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Scrolling, as UI Automation wants it: in percent of the way there is, for each direction.

#![allow(non_upper_case_globals)]

use accesskit::{Action, ActionData, Point, ScrollUnit};
use accesskit_consumer::NodeRef;
use windows::{Win32::UI::Accessibility::*, core::*};

use crate::{
    filters::filter,
    util::{invalid_arg, invalid_operation},
};

/// One of the two directions in which a node can be scrolled.
#[derive(Clone, Copy)]
pub(crate) struct Axis {
    position: f64,
    min: f64,
    max: f64,
    /// How much is in sight, if that is known.
    extent: Option<f64>,
    backward: Action,
    forward: Action,
}

impl Axis {
    fn new(
        [position, min, max]: [Option<f64>; 3],
        extent: Option<f64>,
        [backward, forward]: [Action; 2],
    ) -> Option<Self> {
        let axis = Self {
            position: position?,
            min: min.unwrap_or(0.),
            max: max?,
            extent: extent.filter(|extent| extent.is_finite() && *extent > 0.),
            backward,
            forward,
        };
        let numbers = [axis.position, axis.min, axis.max];
        numbers.iter().all(|n| n.is_finite()).then_some(axis)
    }

    pub(crate) fn horizontal(node: &NodeRef) -> Option<Self> {
        Self::new(
            [node.scroll_x(), node.scroll_x_min(), node.scroll_x_max()],
            node.raw_bounds().map(|bounds| bounds.width()),
            [Action::ScrollLeft, Action::ScrollRight],
        )
    }

    pub(crate) fn vertical(node: &NodeRef) -> Option<Self> {
        Self::new(
            [node.scroll_y(), node.scroll_y_min(), node.scroll_y_max()],
            node.raw_bounds().map(|bounds| bounds.height()),
            [Action::ScrollUp, Action::ScrollDown],
        )
    }

    fn way(&self) -> f64 {
        self.max - self.min
    }

    pub(crate) fn is_scrollable(&self) -> bool {
        self.way() > 0.
    }

    pub(crate) fn percent(&self) -> f64 {
        if !self.is_scrollable() {
            return UIA_ScrollPatternNoScroll;
        }
        ((self.position - self.min) / self.way() * 100.).clamp(0., 100.)
    }

    /// How much of everything is in sight, in percent.
    pub(crate) fn view_size(&self) -> f64 {
        match self.extent {
            Some(extent) if self.is_scrollable() => extent / (extent + self.way()) * 100.,
            _ => 100.,
        }
    }
}

type Requests = Vec<(Action, ActionData)>;

fn scroll_to(node: &NodeRef, x: Option<f64>, y: Option<f64>) -> Result<Requests> {
    if x.is_none() && y.is_none() {
        return Ok(Vec::new());
    }
    if !node.supports_action(Action::SetScrollOffset, &filter) {
        return Err(invalid_operation());
    }
    let to = Point::new(
        x.or(node.scroll_x()).unwrap_or(0.),
        y.or(node.scroll_y()).unwrap_or(0.),
    );
    Ok(vec![(
        Action::SetScrollOffset,
        ActionData::SetScrollOffset(to),
    )])
}

fn scrollable(axis: Option<Axis>) -> Result<Axis> {
    axis.filter(Axis::is_scrollable)
        .ok_or_else(invalid_operation)
}

pub(crate) fn set_percent(node: &NodeRef, horizontal: f64, vertical: f64) -> Result<Requests> {
    for percent in [horizontal, vertical] {
        if percent != UIA_ScrollPatternNoScroll && !(0. ..=100.).contains(&percent) {
            return Err(invalid_arg());
        }
    }
    let target = |axis: Option<Axis>, percent: f64| -> Result<Option<f64>> {
        if percent == UIA_ScrollPatternNoScroll {
            return Ok(None);
        }
        let axis = scrollable(axis)?;
        Ok(Some(axis.min + axis.way() * percent / 100.))
    };
    let x = target(Axis::horizontal(node), horizontal)?;
    let y = target(Axis::vertical(node), vertical)?;
    scroll_to(node, x, y)
}

pub(crate) fn scroll(
    node: &NodeRef,
    horizontal: ScrollAmount,
    vertical: ScrollAmount,
) -> Result<Requests> {
    /// Whether it is forward, and how far.
    fn parse(amount: ScrollAmount) -> Result<Option<(bool, ScrollUnit)>> {
        Ok(match amount {
            ScrollAmount_NoAmount => None,
            ScrollAmount_LargeDecrement => Some((false, ScrollUnit::Page)),
            ScrollAmount_SmallDecrement => Some((false, ScrollUnit::Item)),
            ScrollAmount_LargeIncrement => Some((true, ScrollUnit::Page)),
            ScrollAmount_SmallIncrement => Some((true, ScrollUnit::Item)),
            _ => return Err(invalid_arg()),
        })
    }
    let amounts = [parse(horizontal)?, parse(vertical)?];
    let axes = [Axis::horizontal(node), Axis::vertical(node)];
    let mut requests = Vec::new();
    let mut targets = [None, None];
    for ((amount, axis), target) in amounts.into_iter().zip(axes).zip(&mut targets) {
        let Some((is_forward, unit)) = amount else {
            continue;
        };
        let axis = scrollable(axis)?;
        let action = if is_forward {
            axis.forward
        } else {
            axis.backward
        };
        // The program knows best how far that is.
        if node.supports_action(action, &filter) {
            requests.push((action, ActionData::ScrollUnit(unit)));
            continue;
        }
        let page = axis.extent.unwrap_or(axis.way() / 10.);
        let distance = match unit {
            ScrollUnit::Page => page,
            ScrollUnit::Item => page / 10.,
        };
        let to = axis.position + if is_forward { distance } else { -distance };
        *target = Some(to.clamp(axis.min, axis.max));
    }
    requests.extend(scroll_to(node, targets[0], targets[1])?);
    Ok(requests)
}
