//! Deck layout schema: pages of blocks on a fixed grid, each page tied to the
//! game contexts it is shown in. Built so a later editor can let users place
//! blocks; phase 1 ships one default layout (`default_layout.json`).

use std::collections::BTreeSet;
#[cfg(test)]
use std::collections::HashSet;

#[cfg(any(test, feature = "deck-demo"))]
use sc_field_catalog::Access;
use serde::{Deserialize, Serialize};

use super::context::{OperatorMode, Regime, Role};

/// The whole deck: grid size and pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub version: u32,
    pub grid: Grid,
    pub pages: Vec<Page>,
}

/// Cells per page, landscape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    pub cols: u8,
    pub rows: u8,
}

/// One screen of blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    /// Unique page name, e.g. `PILOT`.
    pub name: String,
    /// i18n key of the page title (`deck.page.*`).
    pub title_key: String,
    /// Contexts in which the page is picked automatically. Empty: never
    /// picked automatically, only by hand.
    #[serde(default)]
    pub contexts: Vec<ContextRule>,
    /// Restricts the page to one vehicle (`class_name`, e.g. `RSI_Aurora_MR`).
    #[serde(default)]
    pub vehicle: Option<String>,
    pub blocks: Vec<Block>,
}

/// A set of facts a context must have; `None` accepts any value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ContextRule {
    pub regime: Option<Regime>,
    pub role: Option<Role>,
    pub operator_mode: Option<OperatorMode>,
}

/// One block on a page, placed at `x`,`y` and spanning `w`×`h` cells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    /// Unique across the layout; presses address blocks by it.
    pub id: String,
    pub kind: BlockKind,
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
    #[serde(default)]
    pub props: BlockProps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    /// Shows an on/off field and fires its toggle action.
    Toggle,
    /// Shows an enum field and steps it with its cycle actions.
    Cycle,
    /// Fires `props.action`; may also show `props.field`.
    Trigger,
    /// Shows a field.
    Value,
    /// Shows a warning-panel state.
    Annunciator,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BlockProps {
    /// Catalog field id (`sc-field-catalog`).
    pub field: Option<String>,
    /// Game action name for triggers.
    pub action: Option<String>,
    /// The client measures the press length and sends it as `hold_ms`.
    pub hold: bool,
    /// i18n key of the block label (`deck.block.*`).
    pub label_key: Option<String>,
    /// Free-form rendering hint for the UI.
    pub style: Option<String>,
}

/// The layout shipped with the app.
pub fn default_layout() -> Layout {
    serde_json::from_str(include_str!("default_layout.json"))
        .expect("default_layout.json matches the layout schema")
}

/// Checks a layout before it is served: known fields with the right access,
/// triggers with an action, blocks inside the grid without overlap, unique
/// page names and block ids. (Phase 1 serves only the built-in layout, which a test validates.)
#[cfg(test)]
pub fn validate(layout: &Layout) -> Result<(), String> {
    let Grid { cols, rows } = layout.grid;
    if cols == 0 || rows == 0 {
        return Err("grid needs at least one column and one row".into());
    }
    let mut page_names = HashSet::new();
    let mut block_ids = HashSet::new();
    for page in &layout.pages {
        if !page_names.insert(page.name.as_str()) {
            return Err(format!("duplicate page name `{}`", page.name));
        }
        let mut taken = vec![false; usize::from(cols) * usize::from(rows)];
        for block in &page.blocks {
            let at = format!("page `{}`, block `{}`", page.name, block.id);
            if !block_ids.insert(block.id.as_str()) {
                return Err(format!("{at}: duplicate block id"));
            }
            validate_props(block).map_err(|e| format!("{at}: {e}"))?;
            let (x, y, w, h) = (
                u16::from(block.x),
                u16::from(block.y),
                u16::from(block.w),
                u16::from(block.h),
            );
            if w == 0 || h == 0 || x + w > u16::from(cols) || y + h > u16::from(rows) {
                return Err(format!("{at}: outside the {cols}x{rows} grid"));
            }
            for cy in y..y + h {
                for cx in x..x + w {
                    let cell = usize::from(cy) * usize::from(cols) + usize::from(cx);
                    if std::mem::replace(&mut taken[cell], true) {
                        return Err(format!("{at}: overlaps another block at {cx},{cy}"));
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
fn validate_props(block: &Block) -> Result<(), String> {
    let field = match &block.props.field {
        Some(id) => {
            Some(sc_field_catalog::field(id).ok_or_else(|| format!("unknown field `{id}`"))?)
        }
        None => None,
    };
    let needs_field = || format!("a {:?} block needs a field", block.kind);
    match block.kind {
        BlockKind::Toggle => {
            let def = field.ok_or_else(needs_field)?;
            if !matches!(def.access, Access::Toggle { .. }) {
                return Err(format!("field `{}` cannot be toggled", def.id));
            }
        }
        BlockKind::Cycle => {
            let def = field.ok_or_else(needs_field)?;
            if !matches!(def.access, Access::Cycle { .. }) {
                return Err(format!("field `{}` cannot be cycled", def.id));
            }
        }
        BlockKind::Value | BlockKind::Annunciator => {
            field.ok_or_else(needs_field)?;
        }
        BlockKind::Trigger => {
            if block.props.action.as_deref().is_none_or(str::is_empty) {
                return Err("a trigger block needs an action".into());
            }
        }
    }
    Ok(())
}

/// Every catalog field the layout shows, deduplicated.
pub fn field_ids(layout: &Layout) -> Vec<&str> {
    let ids: BTreeSet<&str> = blocks(layout)
        .filter_map(|b| b.props.field.as_deref())
        .collect();
    ids.into_iter().collect()
}

/// Every game action a block of the layout can fire: trigger actions plus the
/// toggle/cycle actions of toggle and cycle fields. Deduplicated.
#[cfg(any(test, feature = "deck-demo"))]
pub fn action_names(layout: &Layout) -> Vec<&str> {
    let mut names = BTreeSet::new();
    for block in blocks(layout) {
        if block.kind == BlockKind::Trigger {
            names.extend(block.props.action.as_deref());
        }
        let def = block.props.field.as_deref().and_then(sc_field_catalog::field);
        match (block.kind, def.map(|d| d.access)) {
            (BlockKind::Toggle, Some(Access::Toggle { action, .. })) => {
                names.insert(action);
            }
            (BlockKind::Cycle, Some(Access::Cycle { forward, back })) => {
                names.insert(forward);
                names.insert(back);
            }
            _ => {}
        }
    }
    names.into_iter().collect()
}

/// Trigger actions the layout sends with a measured hold. Deduplicated.
#[cfg(any(test, feature = "deck-demo"))]
pub fn held_action_names(layout: &Layout) -> Vec<&str> {
    let names: BTreeSet<&str> = blocks(layout)
        .filter(|b| b.kind == BlockKind::Trigger && b.props.hold)
        .filter_map(|b| b.props.action.as_deref())
        .collect();
    names.into_iter().collect()
}

fn blocks(layout: &Layout) -> impl Iterator<Item = &Block> {
    layout.pages.iter().flat_map(|p| p.blocks.iter())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(id: &str, kind: BlockKind, x: u8, y: u8, field: Option<&str>) -> Block {
        Block {
            id: id.into(),
            kind,
            x,
            y,
            w: 1,
            h: 1,
            props: BlockProps {
                field: field.map(Into::into),
                ..BlockProps::default()
            },
        }
    }

    fn one_page(blocks: Vec<Block>) -> Layout {
        Layout {
            version: 1,
            grid: Grid { cols: 6, rows: 4 },
            pages: vec![Page {
                name: "P".into(),
                title_key: "deck.page.p".into(),
                contexts: vec![],
                vehicle: None,
                blocks,
            }],
        }
    }

    #[test]
    fn default_layout_validates() {
        let layout = default_layout();
        assert_eq!(validate(&layout), Ok(()));
        let names: Vec<&str> = layout.pages.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["PILOT", "SHIP", "SELF", "MINE", "SALV", "SCAN"]);
        assert_eq!(layout.grid, Grid { cols: 6, rows: 4 });
    }

    #[test]
    fn default_layout_actions_include_toggle_field_actions() {
        let layout = default_layout();
        let names = action_names(&layout);
        assert!(names.contains(&"v_toggle_landing_system"), "gear toggle");
        assert!(names.contains(&"v_ifcs_vector_decoupling_toggle"), "ifcs_coupled toggle");
        assert!(names.contains(&"v_invoke_ping"), "trigger");
        assert_eq!(
            held_action_names(&layout),
            ["v_invoke_ping", "v_scanning_trigger_scan"]
        );
    }

    /// The game action a press of `block` fires, if any.
    fn fired_action(block: &Block) -> Option<&str> {
        if block.kind == BlockKind::Trigger {
            return block.props.action.as_deref();
        }
        let def = block.props.field.as_deref().and_then(sc_field_catalog::field)?;
        match (block.kind, def.access) {
            (BlockKind::Toggle, Access::Toggle { action, .. }) => Some(action),
            (BlockKind::Cycle, Access::Cycle { forward, .. }) => Some(forward),
            _ => None,
        }
    }

    /// Page-switching buttons change the operator or master mode (cycling them, or quantum
    /// mode, which switches to Quantum Navigation): the page can change under the finger.
    fn switches_page(block: &Block) -> bool {
        block.kind == BlockKind::Trigger
            && (matches!(
                block.props.field.as_deref(),
                Some("master_mode" | "operator_mode" | "qt_state")
            ) || matches!(
                block.props.action.as_deref(),
                Some("v_master_mode_cycle" | "v_operator_mode_cycle_forward" | "v_set_quantum_mode")
            ))
    }

    /// Actions a stray re-tap must never hit.
    fn dangerous(action: &str) -> bool {
        matches!(action, "v_emergency_exit" | "v_toggle_landing_system")
            || ["eject", "jettison", "self_destruct"].iter().any(|w| action.contains(w))
    }

    fn covers(b: &Block, (x, y): (u8, u8)) -> bool {
        (b.x..b.x + b.w).contains(&x) && (b.y..b.y + b.h).contains(&y)
    }

    /// Each page-switching button sits in the same cell on every page that has it, so a
    /// quick re-tap after the page changed hits the same button again.
    #[test]
    fn mode_buttons_keep_their_cell_on_every_page() {
        let layout = default_layout();
        let mut cells: std::collections::BTreeMap<&str, (u8, u8, u8, u8)> = Default::default();
        for page in &layout.pages {
            for block in page.blocks.iter().filter(|b| switches_page(b)) {
                let action = block.props.action.as_deref().expect("mode trigger has an action");
                let cell = (block.x, block.y, block.w, block.h);
                let first = *cells.entry(action).or_insert(cell);
                assert_eq!(cell, first, "page {}: `{action}` moved", page.name);
            }
        }
        assert_eq!(
            cells.keys().copied().collect::<Vec<_>>(),
            ["v_master_mode_cycle", "v_operator_mode_cycle_forward", "v_set_quantum_mode"]
        );
        // Master/operator mode cells fire nothing else on any page.
        for page in &layout.pages {
            for action in ["v_master_mode_cycle", "v_operator_mode_cycle_forward"] {
                let (x, y, _, _) = cells[action];
                for block in page.blocks.iter().filter(|b| covers(b, (x, y))) {
                    let same = block.props.action.as_deref() == Some(action);
                    let inert = matches!(block.kind, BlockKind::Value | BlockKind::Annunciator);
                    assert!(
                        same || inert,
                        "page {}: `{}` sits in the cell of `{action}`",
                        page.name,
                        block.id
                    );
                }
            }
        }
        // The operator mode can be cycled on every page the cycle passes through.
        for name in ["PILOT", "SHIP", "MINE", "SALV", "SCAN"] {
            let page = layout.pages.iter().find(|p| p.name == name).unwrap();
            assert!(
                page.blocks
                    .iter()
                    .any(|b| b.props.action.as_deref() == Some("v_operator_mode_cycle_forward")),
                "{name} lacks the operator mode button"
            );
        }
    }

    /// No page puts a dangerous action (emergency exit, gear, eject, jettison,
    /// self-destruct) into a cell where any page has a page-switching button.
    #[test]
    fn no_dangerous_action_under_a_page_switch() {
        let layout = default_layout();
        let switching: Vec<(&str, &Block)> = layout
            .pages
            .iter()
            .flat_map(|p| {
                let name = p.name.as_str();
                p.blocks.iter().filter(|b| switches_page(b)).map(move |b| (name, b))
            })
            .collect();
        assert!(!switching.is_empty());
        for page in &layout.pages {
            for block in &page.blocks {
                let Some(action) = fired_action(block).filter(|a| dangerous(a)) else {
                    continue;
                };
                for (other, sw) in &switching {
                    let overlap = (sw.x..sw.x + sw.w)
                        .any(|x| (sw.y..sw.y + sw.h).any(|y| covers(block, (x, y))));
                    assert!(
                        !overlap,
                        "page {}: `{}` ({action}) shares a cell with `{}` on {other}",
                        page.name,
                        block.id,
                        sw.id
                    );
                }
            }
        }
        assert!(dangerous("v_emergency_exit") && dangerous("v_jettison_volatile_cargo"));
        assert!(!dangerous("v_atc_request"));
    }

    #[test]
    fn field_ids_are_deduplicated() {
        let layout = one_page(vec![
            block("a", BlockKind::Value, 0, 0, Some("speed")),
            block("b", BlockKind::Value, 1, 0, Some("speed")),
            block("c", BlockKind::Toggle, 2, 0, Some("gear")),
        ]);
        assert_eq!(field_ids(&layout), ["gear", "speed"]);
    }

    #[test]
    fn validate_rejects_overlap() {
        let mut wide = block("a", BlockKind::Value, 0, 0, Some("speed"));
        wide.w = 2;
        let layout = one_page(vec![wide, block("b", BlockKind::Value, 1, 0, Some("hull"))]);
        let err = validate(&layout).unwrap_err();
        assert!(err.contains("overlaps"), "{err}");
    }

    #[test]
    fn validate_rejects_outside_grid() {
        let mut huge = block("a", BlockKind::Value, 5, 0, Some("speed"));
        huge.w = 255;
        let err = validate(&one_page(vec![huge])).unwrap_err();
        assert!(err.contains("outside"), "{err}");
        let mut empty = block("b", BlockKind::Value, 0, 0, Some("speed"));
        empty.h = 0;
        assert!(validate(&one_page(vec![empty])).is_err());
    }

    #[test]
    fn validate_rejects_unknown_field() {
        let layout = one_page(vec![block("a", BlockKind::Value, 0, 0, Some("warp_drive"))]);
        let err = validate(&layout).unwrap_err();
        assert!(err.contains("unknown field `warp_drive`"), "{err}");
    }

    #[test]
    fn validate_rejects_toggle_on_readonly_field() {
        let layout = one_page(vec![block("a", BlockKind::Toggle, 0, 0, Some("speed"))]);
        let err = validate(&layout).unwrap_err();
        assert!(err.contains("cannot be toggled"), "{err}");
        let cycle = one_page(vec![block("a", BlockKind::Cycle, 0, 0, Some("gear"))]);
        assert!(validate(&cycle).unwrap_err().contains("cannot be cycled"));
    }

    #[test]
    fn validate_rejects_trigger_without_action() {
        let layout = one_page(vec![block("a", BlockKind::Trigger, 0, 0, None)]);
        assert!(validate(&layout).unwrap_err().contains("needs an action"));
    }

    #[test]
    fn validate_rejects_duplicate_names() {
        let mut layout = one_page(vec![block("a", BlockKind::Value, 0, 0, Some("speed"))]);
        layout.pages.push(layout.pages[0].clone());
        let err = validate(&layout).unwrap_err();
        assert!(err.contains("duplicate page name"), "{err}");
        layout.pages[1].name = "Q".into();
        let err = validate(&layout).unwrap_err();
        assert!(err.contains("duplicate block id"), "{err}");
    }
}
