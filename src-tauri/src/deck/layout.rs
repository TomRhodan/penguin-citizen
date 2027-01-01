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
    /// Framed regions of the grid. Decoration only: presses address blocks.
    #[serde(default)]
    pub groups: Vec<Group>,
    pub blocks: Vec<Block>,
}

/// A titled frame around a rectangle of cells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    /// i18n key of the frame title (`deck.group.*`).
    pub title_key: String,
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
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
    /// How the client draws the block; `None` means the default of its kind.
    pub style: Option<BlockStyle>,
    /// Extra catalog fields a composite instrument reads (value blocks only).
    pub fields: Vec<String>,
}

/// How a block is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockStyle {
    Readout,
    Ring,
    Tanks,
    Shield,
    Lamps,
    Quantum,
    Text,
    Switch,
    Segmented,
    Key,
    Guarded,
    Lamp,
    /// The tracked contract. It is not a catalog field, so the block has none.
    Contract,
}

/// The style a block is drawn in: its own, else the default of its kind.
/// (The client applies the same defaults; the server only validates with it.)
#[cfg_attr(not(test), allow(dead_code))]
pub fn effective_style(block: &Block) -> BlockStyle {
    block.props.style.unwrap_or(match block.kind {
        BlockKind::Value => BlockStyle::Readout,
        BlockKind::Toggle => BlockStyle::Switch,
        BlockKind::Cycle => BlockStyle::Segmented,
        BlockKind::Trigger => BlockStyle::Key,
        BlockKind::Annunciator => BlockStyle::Lamp,
    })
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
        validate_groups(page, cols, rows).map_err(|e| format!("page `{}`: {e}", page.name))?;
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

/// A grid rectangle as `(left, top, right, bottom)`, right/bottom exclusive.
#[cfg(test)]
type Rect = (u16, u16, u16, u16);

/// Groups lie inside the grid, do not overlap, and every block is wholly inside
/// one group or outside all of them.
#[cfg(test)]
fn validate_groups(page: &Page, cols: u8, rows: u8) -> Result<(), String> {
    let rect = |x: u8, y: u8, w: u8, h: u8| {
        (u16::from(x), u16::from(y), u16::from(x) + u16::from(w), u16::from(y) + u16::from(h))
    };
    let meets = |a: Rect, b: Rect| {
        a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
    };
    let inside = |a: Rect, b: Rect| {
        a.0 >= b.0 && a.1 >= b.1 && a.2 <= b.2 && a.3 <= b.3
    };
    let mut seen: Vec<(&Group, Rect)> = Vec::new();
    for g in &page.groups {
        if g.title_key.is_empty() {
            return Err("a group needs a title_key".into());
        }
        let r = rect(g.x, g.y, g.w, g.h);
        if g.w == 0 || g.h == 0 || r.2 > u16::from(cols) || r.3 > u16::from(rows) {
            return Err(format!("group `{}`: outside the {cols}x{rows} grid", g.title_key));
        }
        if let Some((other, _)) = seen.iter().find(|(_, o)| meets(r, *o)) {
            return Err(format!(
                "group `{}`: overlaps group `{}`",
                g.title_key, other.title_key
            ));
        }
        seen.push((g, r));
    }
    for block in &page.blocks {
        let b = rect(block.x, block.y, block.w, block.h);
        let touched: Vec<_> = seen.iter().filter(|(_, r)| meets(b, *r)).collect();
        match touched.as_slice() {
            [] => {}
            [(_, r)] if inside(b, *r) => {}
            _ => {
                return Err(format!(
                    "block `{}`: straddles a group border",
                    block.id
                ));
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
    let style = effective_style(block);
    let allowed = match block.kind {
        BlockKind::Value => matches!(
            style,
            BlockStyle::Readout
                | BlockStyle::Ring
                | BlockStyle::Tanks
                | BlockStyle::Shield
                | BlockStyle::Lamps
                | BlockStyle::Quantum
                | BlockStyle::Text
                | BlockStyle::Contract
        ),
        BlockKind::Toggle => style == BlockStyle::Switch,
        BlockKind::Cycle => style == BlockStyle::Segmented,
        BlockKind::Trigger => {
            matches!(style, BlockStyle::Key | BlockStyle::Guarded)
                || (style == BlockStyle::Segmented
                    && field.is_some_and(|d| d.kind == sc_field_catalog::Kind::Enum))
        }
        BlockKind::Annunciator => style == BlockStyle::Lamp,
    };
    if !allowed {
        return Err(format!("style {style:?} is not allowed for a {:?} block", block.kind));
    }
    if !block.props.fields.is_empty() && block.kind != BlockKind::Value {
        return Err("`fields` is only allowed on value blocks".into());
    }
    for id in &block.props.fields {
        if sc_field_catalog::field(id).is_none() {
            return Err(format!("unknown field `{id}`"));
        }
    }
    if matches!(
        style,
        BlockStyle::Tanks | BlockStyle::Shield | BlockStyle::Lamps | BlockStyle::Quantum
    ) && block.props.fields.is_empty()
    {
        return Err(format!("style {style:?} needs `fields`"));
    }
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
        // Tanks and lamps read only `fields`, the contract reads none; every other value has one `field`.
        BlockKind::Value if matches!(style, BlockStyle::Tanks | BlockStyle::Lamps | BlockStyle::Contract) => {}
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
        .flat_map(|b| {
            b.props
                .field
                .iter()
                .chain(&b.props.fields)
                .map(String::as_str)
        })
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
                groups: vec![],
                blocks,
            }],
        }
    }

    #[test]
    fn default_layout_validates() {
        let layout = default_layout();
        assert_eq!(validate(&layout), Ok(()));
        let names: Vec<&str> = layout.pages.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["PILOT", "SHIP", "SELF", "MINE", "SALV", "SCAN", "CONTRACT"]);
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

    /// The contract page has no contexts: it opens only by its tab.
    #[test]
    fn contract_page_is_never_picked_automatically() {
        let layout = default_layout();
        let page = layout.pages.iter().find(|p| p.name == "CONTRACT").unwrap();
        assert!(page.contexts.is_empty() && page.vehicle.is_none());
        assert_eq!(effective_style(&page.blocks[0]), BlockStyle::Contract);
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

    fn styled(mut b: Block, style: BlockStyle) -> Block {
        b.props.style = Some(style);
        b
    }

    fn group(x: u8, y: u8, w: u8, h: u8) -> Group {
        Group { title_key: "deck.group.t".into(), x, y, w, h }
    }

    #[test]
    fn validate_rejects_style_not_allowed_for_kind() {
        let b = styled(block("a", BlockKind::Toggle, 0, 0, Some("gear")), BlockStyle::Ring);
        let err = validate(&one_page(vec![b])).unwrap_err();
        assert!(err.contains("style"), "{err}");
    }

    #[test]
    fn validate_rejects_fields_on_non_value() {
        let mut b = block("a", BlockKind::Trigger, 0, 0, None);
        b.props.action = Some("v_invoke_ping".into());
        b.props.fields = vec!["hull".into()];
        assert!(validate(&one_page(vec![b])).is_err());
    }

    #[test]
    fn validate_rejects_unknown_extra_field() {
        let mut b = block("a", BlockKind::Value, 0, 0, Some("shields"));
        b.props.fields = vec!["nope".into()];
        let err = validate(&one_page(vec![b])).unwrap_err();
        assert!(err.contains("unknown field"), "{err}");
    }

    #[test]
    fn validate_requires_fields_for_composite_styles() {
        let b = styled(block("a", BlockKind::Value, 0, 0, Some("shields")), BlockStyle::Shield);
        assert!(validate(&one_page(vec![b])).unwrap_err().contains("needs `fields`"));
    }

    #[test]
    fn validate_allows_tanks_and_lamps_without_field() {
        for style in [BlockStyle::Tanks, BlockStyle::Lamps] {
            let mut b = styled(block("a", BlockKind::Value, 0, 0, None), style);
            b.props.fields = vec!["hull".into()];
            assert_eq!(validate(&one_page(vec![b])), Ok(()), "{style:?}");
        }
        let mut b = styled(block("a", BlockKind::Value, 0, 0, None), BlockStyle::Shield);
        b.props.fields = vec!["shield_front".into()];
        assert!(validate(&one_page(vec![b])).is_err(), "shield needs its overall field");
        let b = block("a", BlockKind::Value, 0, 0, None);
        assert!(validate(&one_page(vec![b])).is_err(), "readout needs a field");
    }

    #[test]
    fn validate_allows_segmented_trigger_only_on_enum_field() {
        let mut ok = block("a", BlockKind::Trigger, 0, 0, Some("operator_mode"));
        ok.props.action = Some("v_operator_mode_cycle_forward".into());
        assert_eq!(validate(&one_page(vec![styled(ok, BlockStyle::Segmented)])), Ok(()));
        let mut bad = block("b", BlockKind::Trigger, 0, 0, Some("speed"));
        bad.props.action = Some("v_invoke_ping".into());
        assert!(validate(&one_page(vec![styled(bad, BlockStyle::Segmented)])).is_err());
    }

    #[test]
    fn validate_rejects_group_overlap() {
        let mut layout = one_page(vec![]);
        layout.pages[0].groups = vec![group(0, 0, 2, 2), group(1, 1, 2, 2)];
        assert!(validate(&layout).unwrap_err().contains("overlaps"));
    }

    #[test]
    fn validate_rejects_group_outside_grid() {
        let mut layout = one_page(vec![]);
        layout.pages[0].groups = vec![group(5, 0, 2, 1)];
        assert!(validate(&layout).unwrap_err().contains("outside"));
    }

    #[test]
    fn validate_rejects_block_straddling_group() {
        let mut wide = block("a", BlockKind::Value, 1, 1, Some("speed"));
        wide.w = 2;
        let mut layout = one_page(vec![wide]);
        layout.pages[0].groups = vec![group(0, 0, 2, 2)];
        let err = validate(&layout).unwrap_err();
        assert!(err.contains("straddles"), "{err}");
        // Wholly inside, or wholly outside, is fine.
        layout.pages[0].blocks = vec![
            block("a", BlockKind::Value, 1, 1, Some("speed")),
            block("b", BlockKind::Value, 3, 0, Some("hull")),
        ];
        assert_eq!(validate(&layout), Ok(()));
    }

    #[test]
    fn field_ids_include_extra_fields() {
        let mut b = block("a", BlockKind::Value, 0, 0, Some("shields"));
        b.props.fields = vec!["shield_front".into(), "hull".into()];
        assert_eq!(field_ids(&one_page(vec![b])), ["hull", "shield_front", "shields"]);
    }

    #[test]
    fn effective_style_defaults() {
        let of = |k| effective_style(&block("a", k, 0, 0, None));
        assert_eq!(of(BlockKind::Value), BlockStyle::Readout);
        assert_eq!(of(BlockKind::Toggle), BlockStyle::Switch);
        assert_eq!(of(BlockKind::Cycle), BlockStyle::Segmented);
        assert_eq!(of(BlockKind::Trigger), BlockStyle::Key);
        assert_eq!(of(BlockKind::Annunciator), BlockStyle::Lamp);
    }

    /// `(id, kind, field, action, hold)` of an interactive block.
    type Press<'a, K> = (&'a str, K, Option<&'a str>, Option<&'a str>, bool);

    /// Every interactive block of the layout before the console redesign. The
    /// redesign may move and restyle them, never change what a press does.
    const INTERACTIVE_BEFORE: &[Press<'static, &str>] = &[
        ("pilot.operator_mode", "trigger", Some("operator_mode"), Some("v_operator_mode_cycle_forward"), false),
        ("pilot.master_mode", "trigger", Some("master_mode"), Some("v_master_mode_cycle"), false),
        ("pilot.gear", "toggle", Some("gear"), None, false),
        ("pilot.vtol", "toggle", Some("vtol"), None, false),
        ("pilot.lights", "toggle", Some("lights"), None, false),
        ("pilot.light_amp", "toggle", Some("light_amp"), None, false),
        ("pilot.ifcs_coupled", "toggle", Some("ifcs_coupled"), None, false),
        ("pilot.ifcs_cruise", "toggle", Some("ifcs_cruise"), None, false),
        ("pilot.pwr_all", "toggle", Some("pwr_all"), None, false),
        ("pilot.ping", "trigger", None, Some("v_invoke_ping"), true),
        ("pilot.atc_request", "trigger", None, Some("v_atc_request"), false),
        ("pilot.quantum_mode", "trigger", Some("qt_state"), Some("v_set_quantum_mode"), false),
        ("pilot.emergency_exit", "trigger", None, Some("v_emergency_exit"), false),
        ("ship.pwr_all", "toggle", Some("pwr_all"), None, false),
        ("ship.pwr_engines", "toggle", Some("pwr_engines"), None, false),
        ("ship.pwr_weapons", "toggle", Some("pwr_weapons"), None, false),
        ("ship.pwr_shields", "toggle", Some("pwr_shields"), None, false),
        ("ship.doors_open", "toggle", Some("doors_open"), None, false),
        ("ship.doors_lock", "toggle", Some("doors_lock"), None, false),
        ("ship.gear", "toggle", Some("gear"), None, false),
        ("ship.vtol", "toggle", Some("vtol"), None, false),
        ("ship.lights", "toggle", Some("lights"), None, false),
        ("ship.light_amp", "toggle", Some("light_amp"), None, false),
        ("ship.portlocks", "trigger", None, Some("v_toggle_all_portlocks"), false),
        ("ship.refuel_mode", "trigger", None, Some("v_set_refuel_mode"), false),
        ("ship.wpn_gimbal", "toggle", Some("wpn_gimbal"), None, false),
        ("ship.wpn_stagger", "toggle", Some("wpn_stagger"), None, false),
        ("ship.remote_turret_1", "trigger", None, Some("v_enter_remote_turret_1"), false),
        ("ship.remote_turret_2", "trigger", None, Some("v_enter_remote_turret_2"), false),
        ("ship.remote_turret_3", "trigger", None, Some("v_enter_remote_turret_3"), false),
        ("ship.master_mode", "trigger", Some("master_mode"), Some("v_master_mode_cycle"), false),
        ("ship.operator_mode", "trigger", Some("operator_mode"), Some("v_operator_mode_cycle_forward"), false),
        ("ship.flight_ready", "trigger", None, Some("v_flightready"), false),
        ("ship.emergency_exit", "trigger", None, Some("v_emergency_exit"), false),
        ("self.visor_wipe", "trigger", None, Some("visor_wipe"), false),
        ("self.mobiglas", "trigger", None, Some("mobiglas"), false),
        ("self.starmap", "trigger", None, Some("v_starmap"), false),
        ("self.flashlight", "trigger", None, Some("toggle_flashlight"), false),
        ("self.helmet", "trigger", None, Some("toggleEquipHelmet"), false),
        ("self.inventory", "trigger", None, Some("pc_pit_inventory"), false),
        ("mine.master_mode", "trigger", Some("master_mode"), Some("v_master_mode_cycle"), false),
        ("mine.operator_mode", "trigger", Some("operator_mode"), Some("v_operator_mode_cycle_forward"), false),
        ("mine.consumable_1", "trigger", None, Some("v_mining_use_consumable1"), false),
        ("mine.consumable_2", "trigger", None, Some("v_mining_use_consumable2"), false),
        ("mine.consumable_3", "trigger", None, Some("v_mining_use_consumable3"), false),
        ("mine.permanent_modifier", "trigger", None, Some("v_mining_use_permanent_modifier"), false),
        ("mine.laser_type", "trigger", None, Some("v_toggle_mining_laser_type"), false),
        ("mine.gear", "toggle", Some("gear"), None, false),
        ("mine.jettison_volatile", "trigger", None, Some("v_jettison_volatile_cargo"), false),
        ("mine.scan", "trigger", None, Some("v_scanning_trigger_scan"), true),
        ("mine.ping", "trigger", None, Some("v_invoke_ping"), true),
        ("mine.atc_request", "trigger", None, Some("v_atc_request"), false),
        ("mine.lights", "toggle", Some("lights"), None, false),
        ("mine.quantum_mode", "trigger", Some("qt_state"), Some("v_set_quantum_mode"), false),
        ("salv.salvage_gimbal", "trigger", None, Some("v_salvage_toggle_gimbal_mode"), false),
        ("salv.modifiers_left", "trigger", None, Some("v_salvage_cycle_modifiers_left"), false),
        ("salv.modifiers_right", "trigger", None, Some("v_salvage_cycle_modifiers_right"), false),
        ("salv.modifiers_structural", "trigger", None, Some("v_salvage_cycle_modifiers_structural"), false),
        ("salv.focus_fracture", "trigger", None, Some("v_salvage_focus_fracture"), false),
        ("salv.focus_disintegrate", "trigger", None, Some("v_salvage_focus_disintegrate"), false),
        ("salv.master_mode", "trigger", Some("master_mode"), Some("v_master_mode_cycle"), false),
        ("salv.operator_mode", "trigger", Some("operator_mode"), Some("v_operator_mode_cycle_forward"), false),
        ("salv.beam_spacing_down", "trigger", None, Some("v_salvage_decrease_beam_spacing"), false),
        ("salv.beam_spacing_up", "trigger", None, Some("v_salvage_increase_beam_spacing"), false),
        ("salv.beam_spacing_axis", "trigger", None, Some("v_salvage_toggle_beam_spacing_axis"), false),
        ("salv.gear", "toggle", Some("gear"), None, false),
        ("salv.tractor_closer", "trigger", None, Some("tractor_beam_vehicle_decrease_distance"), false),
        ("salv.tractor_farther", "trigger", None, Some("tractor_beam_vehicle_increase_distance"), false),
        ("salv.ping", "trigger", None, Some("v_invoke_ping"), true),
        ("salv.atc_request", "trigger", None, Some("v_atc_request"), false),
        ("salv.scan", "trigger", None, Some("v_scanning_trigger_scan"), true),
        ("salv.quantum_mode", "trigger", Some("qt_state"), Some("v_set_quantum_mode"), false),
        ("scan.master_mode", "trigger", Some("master_mode"), Some("v_master_mode_cycle"), false),
        ("scan.gear", "toggle", Some("gear"), None, false),
        ("scan.vtol", "toggle", Some("vtol"), None, false),
        ("scan.lights", "toggle", Some("lights"), None, false),
        ("scan.light_amp", "toggle", Some("light_amp"), None, false),
        ("scan.ifcs_coupled", "toggle", Some("ifcs_coupled"), None, false),
        ("scan.ifcs_cruise", "toggle", Some("ifcs_cruise"), None, false),
        ("scan.ping", "trigger", None, Some("v_invoke_ping"), true),
        ("scan.scan", "trigger", None, Some("v_scanning_trigger_scan"), true),
        ("scan.scan_focus_up", "trigger", None, Some("v_inc_scan_focus_level"), false),
        ("scan.scan_focus_down", "trigger", None, Some("v_dec_scan_focus_level"), false),
        ("scan.atc_request", "trigger", None, Some("v_atc_request"), false),
        ("scan.operator_mode", "trigger", Some("operator_mode"), Some("v_operator_mode_cycle_forward"), false),
    ];

    #[test]
    fn interactive_blocks_survive_redesign() {
        let layout = default_layout();
        let now: Vec<Press<'_, String>> = blocks(&layout)
            .filter(|b| matches!(b.kind, BlockKind::Toggle | BlockKind::Cycle | BlockKind::Trigger))
            .map(|b| {
                (
                    b.id.as_str(),
                    format!("{:?}", b.kind).to_lowercase(),
                    b.props.field.as_deref(),
                    b.props.action.as_deref(),
                    b.props.hold,
                )
            })
            .collect();
        for &(id, kind, field, action, hold) in INTERACTIVE_BEFORE {
            let found = now.iter().find(|n| n.0 == id);
            assert_eq!(
                found,
                Some(&(id, kind.to_string(), field, action, hold)),
                "interactive block `{id}` changed or vanished"
            );
        }
        for n in &now {
            assert!(
                INTERACTIVE_BEFORE.iter().any(|b| b.0 == n.0),
                "new interactive block `{}`",
                n.0
            );
        }
    }

    /// Every `(page, field)` the layout showed before the console redesign.
    /// Composite instruments take over the fields of the blocks they absorb;
    /// shield faces and `qt_*` fields may be added on top.
    const FIELDS_BEFORE: &[(&str, &str)] = &[
        ("PILOT", "speed"), ("PILOT", "shields"), ("PILOT", "hull"), ("PILOT", "h2_fuel"), ("PILOT", "qt_fuel"), ("PILOT", "operator_mode"), ("PILOT", "master_mode"), ("PILOT", "ann_hit"), ("PILOT", "ann_prox"), ("PILOT", "ann_shld"), ("PILOT", "ann_wpn"), ("PILOT", "ann_misl"), ("PILOT", "ann_radr"), ("PILOT", "gear"), ("PILOT", "vtol"), ("PILOT", "lights"), ("PILOT", "light_amp"), ("PILOT", "ifcs_coupled"), ("PILOT", "ifcs_cruise"), ("PILOT", "pwr_all"), ("PILOT", "qt_state"),
        ("SHIP", "pwr_all"), ("SHIP", "pwr_engines"), ("SHIP", "pwr_weapons"), ("SHIP", "pwr_shields"), ("SHIP", "doors_open"), ("SHIP", "doors_lock"), ("SHIP", "gear"), ("SHIP", "vtol"), ("SHIP", "lights"), ("SHIP", "light_amp"), ("SHIP", "wpn_gimbal"), ("SHIP", "wpn_stagger"), ("SHIP", "master_mode"), ("SHIP", "operator_mode"), ("SHIP", "crew_role"), ("SHIP", "seat_name"), ("SHIP", "veh_name"),
        ("SELF", "health"), ("SELF", "heart_rate"), ("SELF", "oxygen"), ("SELF", "body_temp"), ("SELF", "hunger"), ("SELF", "thirst"), ("SELF", "gravity"), ("SELF", "ambient_radiation"), ("SELF", "breathable"), ("SELF", "ext_temp"), ("SELF", "pressure"), ("SELF", "intoxication"), ("SELF", "location"), ("SELF", "jurisdiction"), ("SELF", "crime_stat"), ("SELF", "uec"), ("SELF", "armistice_zone"),
        ("MINE", "speed"), ("MINE", "shields"), ("MINE", "hull"), ("MINE", "h2_fuel"), ("MINE", "master_mode"), ("MINE", "operator_mode"), ("MINE", "ann_hit"), ("MINE", "ann_prox"), ("MINE", "ann_shld"), ("MINE", "ann_wpn"), ("MINE", "ann_misl"), ("MINE", "ann_radr"), ("MINE", "gear"), ("MINE", "lights"), ("MINE", "qt_state"),
        ("SALV", "ann_hit"), ("SALV", "ann_prox"), ("SALV", "ann_shld"), ("SALV", "ann_wpn"), ("SALV", "ann_misl"), ("SALV", "ann_radr"), ("SALV", "master_mode"), ("SALV", "operator_mode"), ("SALV", "gear"), ("SALV", "qt_state"),
        ("SCAN", "speed"), ("SCAN", "shields"), ("SCAN", "hull"), ("SCAN", "h2_fuel"), ("SCAN", "qt_fuel"), ("SCAN", "master_mode"), ("SCAN", "ann_hit"), ("SCAN", "ann_prox"), ("SCAN", "ann_shld"), ("SCAN", "ann_wpn"), ("SCAN", "ann_misl"), ("SCAN", "ann_radr"), ("SCAN", "gear"), ("SCAN", "vtol"), ("SCAN", "lights"), ("SCAN", "light_amp"), ("SCAN", "ifcs_coupled"), ("SCAN", "ifcs_cruise"), ("SCAN", "operator_mode"),
    ];

    #[test]
    fn composite_blocks_cover_absorbed_fields() {
        let layout = default_layout();
        for &(name, field) in FIELDS_BEFORE {
            let page = layout.pages.iter().find(|p| p.name == name).expect("page kept");
            let shown = page.blocks.iter().any(|b| {
                b.props.field.as_deref() == Some(field) || b.props.fields.iter().any(|f| f == field)
            });
            assert!(shown, "page {name} no longer shows `{field}`");
        }
        // Nothing new besides the shield faces and quantum details (ruling 5).
        const ADDED: &[&str] = &[
            "shield_front", "shield_back", "shield_left", "shield_right",
            "qt_spool", "qt_calib", "qt_dest", "qt_eta", "qt_dist",
        ];
        for page in &layout.pages {
            for block in &page.blocks {
                for field in block.props.field.iter().chain(&block.props.fields) {
                    let before = FIELDS_BEFORE.iter().any(|&(p, f)| p == page.name && f == field);
                    assert!(
                        before || ADDED.contains(&field.as_str()),
                        "page {}: `{}` adds field `{field}`",
                        page.name,
                        block.id
                    );
                }
            }
        }
    }
}
