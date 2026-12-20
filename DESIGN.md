---
name: Penguin Citizen
description: A Star Citizen manager for Linux whose every screen reads like a ship's data sheet.
colors:
  ink-0: "#0d1014"
  hull: "#111419"
  panel: "#171b22"
  panel-raised: "#1d222a"
  rule: "#2a313b"
  rule-strong: "#4a5462"
  ivory: "#ebe7df"
  steel: "#a7afb9"
  steel-dim: "#7f8893"
  brass: "#d9a441"
  brass-hover: "#e8b85a"
  brass-ink: "#15120b"
  ok: "#45b98f"
  attention: "#e8873e"
  fault: "#ec5a5f"
typography:
  display:
    fontFamily: "Archivo, Noto Sans, Cantarell, sans-serif"
    fontSize: "2rem"
    fontWeight: 650
    lineHeight: 1.15
    letterSpacing: "-0.015em"
  headline:
    fontFamily: "Archivo, Noto Sans, Cantarell, sans-serif"
    fontSize: "1.357rem"
    fontWeight: 650
    lineHeight: 1.3
  title:
    fontFamily: "Archivo, Noto Sans, Cantarell, sans-serif"
    fontSize: "1.143rem"
    fontWeight: 600
    lineHeight: 1.35
  body:
    fontFamily: "Archivo, Noto Sans, Cantarell, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.5
    fontFeature: "tnum"
  body-sm:
    fontFamily: "Archivo, Noto Sans, Cantarell, sans-serif"
    fontSize: "0.857rem"
    fontWeight: 400
    lineHeight: 1.5
  label:
    fontFamily: "Archivo Narrow, Archivo, sans-serif"
    fontSize: "0.857rem"
    fontWeight: 600
    lineHeight: 1.3
    letterSpacing: "0.1em"
  label-xs:
    fontFamily: "Archivo Narrow, Archivo, sans-serif"
    fontSize: "0.786rem"
    fontWeight: 600
    lineHeight: 1.3
    letterSpacing: "0.08em"
  mono:
    fontFamily: "JetBrains Mono, Noto Sans Mono, monospace"
    fontSize: "0.857rem"
    fontWeight: 400
    lineHeight: 1.5
rounded:
  sm: "3px"
  md: "4px"
  lg: "6px"
spacing:
  s1: "4px"
  s2: "8px"
  s3: "12px"
  s4: "16px"
  s5: "24px"
  s6: "32px"
  s7: "48px"
components:
  button-primary:
    backgroundColor: "{colors.brass}"
    textColor: "{colors.brass-ink}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "7px 14px"
    height: "34px"
  button-primary-hover:
    backgroundColor: "{colors.brass-hover}"
  button-primary-active:
    backgroundColor: "#c8933a"
  button-start:
    backgroundColor: "{colors.brass}"
    textColor: "{colors.brass-ink}"
    typography: "{typography.title}"
    rounded: "{rounded.md}"
    padding: "10px 24px"
    height: "52px"
    width: "280px"
  button-secondary:
    backgroundColor: "transparent"
    textColor: "{colors.ivory}"
    rounded: "{rounded.md}"
    padding: "7px 14px"
    height: "34px"
  button-secondary-hover:
    backgroundColor: "{colors.panel-raised}"
  button-ghost:
    backgroundColor: "transparent"
    textColor: "{colors.steel}"
    rounded: "{rounded.md}"
    padding: "7px 14px"
    height: "34px"
  button-ghost-hover:
    backgroundColor: "{colors.panel-raised}"
    textColor: "{colors.ivory}"
  button-danger:
    backgroundColor: "transparent"
    textColor: "{colors.fault}"
    rounded: "{rounded.md}"
    padding: "7px 14px"
  button-sm:
    typography: "{typography.body-sm}"
    padding: "4px 10px"
    height: "28px"
  input:
    backgroundColor: "{colors.ink-0}"
    textColor: "{colors.ivory}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "8px 12px"
    height: "36px"
  tab:
    textColor: "{colors.steel}"
    typography: "{typography.body}"
    padding: "8px 0 12px"
  tab-selected:
    textColor: "{colors.ivory}"
  section-title:
    textColor: "{colors.steel}"
    typography: "{typography.label}"
    padding: "0 0 8px"
  spec-row:
    textColor: "{colors.ivory}"
    padding: "8px 0"
    height: "44px"
  spec-label:
    textColor: "{colors.steel}"
    typography: "{typography.label}"
  link-go:
    textColor: "{colors.brass}"
    typography: "{typography.body-sm}"
    padding: "2px 0"
  link-go-hover:
    textColor: "{colors.brass-hover}"
  nav-link:
    textColor: "{colors.steel}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "9px 12px"
  nav-link-active:
    backgroundColor: "{colors.panel-raised}"
    textColor: "{colors.ivory}"
  switch-track:
    backgroundColor: "{colors.ink-0}"
    width: "36px"
    height: "20px"
  switch-track-on:
    backgroundColor: "{colors.brass}"
  seg-button:
    textColor: "{colors.steel}"
    typography: "{typography.label-xs}"
    padding: "3px 10px"
  seg-button-selected:
    backgroundColor: "{colors.panel-raised}"
    textColor: "{colors.ivory}"
  badge:
    typography: "{typography.label-xs}"
    rounded: "{rounded.sm}"
    padding: "2px 8px"
  note:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.steel}"
    rounded: "{rounded.md}"
    padding: "12px 16px"
  savebar:
    textColor: "{colors.ivory}"
    rounded: "{rounded.md}"
    padding: "8px 12px 8px 16px"
  card:
    backgroundColor: "{colors.panel}"
    rounded: "{rounded.lg}"
    padding: "24px"
---

# Design System: Penguin Citizen

## Overview

**Creative North Star: "Schiffsprospekt"**

Every screen reads like a ship manufacturer's data sheet. The game's readiness is a specification table you can act on, row by row: a narrow-caps label, a value in ivory, a state pin with its word, and a brass link to the place that fixes it. Structure comes from hairline rules on a hull-black ground, not from boxes, glow or decoration. The system deliberately refuses the launcher default of equal glowing cards on navy with a cyan accent.

Density is that of a reference sheet: data rows sit at one size and rank by weight and case, not by scale. One element owns each view (the brass button), state is always written into a fixed cell and never hidden, and expert depth lives in dense hairline modules one level down. The theme is dark by binding brand commitment.

The system as described here is built in `src/styles/main.css` (tokens, shell, shared components) and `src/styles/pages/play.css` (the "Spielen" page: Start, Startprofile, Startoptionen). Hilfe & Diagnose reuses the Spielen components. Wine & DXVK, Einstellungen, Info and the Einrichtung check list use ruled sections (`.card.ruled`, `.runners-block`) and the shared buttons. The inner tools of Spielversionen (binding matrix, USER.cfg editor, storage) and the later Einrichtung steps still carry pre-redesign page CSS and are **pending migration**; they reach the new palette through the legacy alias bridge described under Colors.

**Key Characteristics:**
- Hull-black ground, one panel layer, hairline rules as the main structuring device.
- Ivory ink, steel secondary, brass as the only accent.
- Narrow tracked caps for labels; Archivo for everything else; JetBrains Mono only for paths, versions, env vars and logs.
- Tabular numerals everywhere.
- State colours only where they mean something, always paired with a word.
- Flat: no shadows on page surfaces, no glow.

## Colors

A near-black, slightly blue-cold hull with warm ivory ink and a single brass accent; state hues are signal colours, not decoration.

### Primary
- **Brass** (`brass`): the only accent. Fills the one primary button per view, marks selection (tab underline, active-profile rule, active nav icon, checked switch, accent badge), focus rings, caret, text selection tint, and in-app links (`link-go`). Hover lightens to **Bright Brass** (`brass-hover`). Text on brass is **Brass Ink** (`brass-ink`), a near-black warm brown.

### Neutral
- **Ink Well** (`ink-0`): the deepest layer, for wells that hold input or machine output: text inputs, switch tracks, log output, diff view, modal footers.
- **Hull** (`hull`): page ground.
- **Panel** (`panel`): the second layer: sidebar, framed panels, notes, modals, select menus.
- **Raised Panel** (`panel-raised`): hover and selected fills (nav links, ghost/secondary button hover, selected segment, skeleton bars).
- **Hairline** (`rule`): every divider and row rule, 1px.
- **Control Edge** (`rule-strong`): borders of controls (inputs, secondary buttons, segmented control, switch track); at least 3:1 against hull.
- **Ivory** (`ivory`): primary text and values.
- **Steel** (`steel`): secondary text, labels, inactive tabs and nav.
- **Dim Steel** (`steel-dim`): tertiary text: details, hints, meta, placeholders, idle pins.

### State
- **Signal Green** (`ok`): ready, installed, operational, positive trend.
- **Signal Orange** (`attention`): needs a look: update available, unsaved changes, starting, degraded, warnings. Also the savebar's tint and border.
- **Signal Red** (`fault`): missing, broken, outage, destructive actions, negative trend.

Tinted fills use the RGB triplets in `main.css` (`--brass-rgb`, `--ok-rgb`, `--attention-rgb`, `--fault-rgb`) at low alpha: 0.07 to 0.08 for fills, 0.4 to 0.6 for borders.

**Legacy alias bridge.** `main.css` maps the pre-redesign names (`--bg-primary`, `--bg-secondary`, `--bg-card`, `--bg-hover`, `--border`, `--border-hover`, `--text-primary`, `--text-secondary`, `--text-muted`, `--accent`, `--accent-hover`, `--accent-dim`, `--danger`, `--success`, `--warning`) onto the new tokens. They exist only so unmigrated page CSS renders in the new palette. New code uses the new names; each page drops the aliases when it is rebuilt.

### Named Rules
**The One Brass Button Rule.** Each view has exactly one brass-filled button (`button-primary`): the start button on Start, "Im Profil speichern" in the savebar on Startoptionen. Everything else is secondary, ghost or danger.

**The Brass Means Act-or-Selected Rule.** Outside that button, brass appears only for selection, focus and in-app links. It is never a background tint for a block, a heading colour, or decoration.

**The Word-With-Colour Rule.** A state colour never stands alone: every pin, badge and note carries its word. Colour without a label is a defect.

## Typography

**Display Font:** Archivo (with Noto Sans, Cantarell)
**Label Font:** Archivo Narrow (with Archivo), tracked uppercase
**Mono Font:** JetBrains Mono (with Noto Sans Mono)

**Character:** A sturdy grotesk for reading and a condensed, tracked-caps voice for the data-sheet labels; mono is a tool, not a style.

Scale: a 1.2 ratio on a 14px base (11, 12, 14, 16, 19, 23, 28px). `font-variant-numeric: tabular-nums` is set on the body.

### Hierarchy
- **Display** (650, 28px, 1.15, -0.015em): page title only ("Spielen").
- **Headline** (650, 19px): modal titles.
- **Title** (600, 16px): profile names, panel headings, the start button label, the launch-profile select.
- **Body** (400 to 600, 14px, 1.5): values, tabs (550), nav (500), buttons (600), option names (550); lead paragraphs cap at 64 to 70ch.
- **Body small** (12px): details, hints, help text, pins, link-go, savebar actions.
- **Label** (Archivo Narrow 600, 12px, 0.1em, uppercase): section titles, spec labels, side-column headings, index heading. Compact spec rows and definition-list terms drop to 11px.
- **Mono** (400, 12px; 11px in logs): install paths, runner names, env vars, versions, logs.

### Named Rules
**The One Size Per Row Rule.** Data rows sit at one size; rank inside a row comes from weight, case and colour (label caps steel, value ivory, detail dim), never from a bigger font.

**The Mono Is For Machines Rule.** JetBrains Mono only for things a machine reads back: paths, versions, runner names, environment variables, logs. Never for headings or labels.

## Layout

Rhythm on 4px steps (`s1` to `s7`: 4, 8, 12, 16, 24, 32, 48px). A few component paddings sit between steps (7px and 9px nav padding, 14px and 10px button padding, 6px gaps) to tune control heights.

**Shell.** Frameless window with a 36px custom titlebar. A fixed 224px sidebar on the panel layer (wordmark, six destinations: Spielen, Einrichtung, Spielversionen, Wine & DXVK, Hilfe & Diagnose, Einstellungen; Info, wiki link and version in a ruled footer). The content area scrolls on hull with 32px padding and 48px at the foot.

**Page header and tabs.** Display title, optional steel subtitle (70ch), then a ruled tab strip; content starts 24px below.

**Start: 2:1 grid.** Main column `2fr`, side column `1fr` with a 280px minimum, 32px gap; collapses to one column below 1080px. Main column order: launch-profile select with saved state, the start button, the readiness spec table, "Beim Spielen", then a collapsed start log. Side column: stacked blocks 24px apart (News with RSI | LUG, server status, community figures), each with a ruled head.

**Startoptionen: index plus column.** A 180px sticky index (label-caps heading, links with a left hairline) beside a content column capped at 760px, 32px gap. Below 960px the index hides. The savebar is sticky at the top of the scroll area. Sections sit 32px apart; option rows are two-column grids (text | control) on hairlines.

**Startprofile: ruled list.** A head with a lead paragraph and secondary actions, then a list capped at 1000px with a top hairline. Each row: name, description and a definition-list of facts on the left; actions right-aligned. The active profile gets a 2px brass rule at its left edge.

## Elevation & Depth

Flat by default. Page surfaces carry no shadows (`--card-shadow: none`); depth is tonal, from ink well to hull to panel to raised panel, with hairlines separating rows. Shadows appear only on things that float above the page.

### Shadow Vocabulary
- **Menu** (`box-shadow: 0 8px 24px rgb(0 0 0 / 0.45)`): menus and popovers.
- **Modal** (`box-shadow: 0 24px 64px rgb(0 0 0 / 0.55)`): modal containers over a `rgb(5 7 10 / 0.72)` scrim.
- **Focus ring** (`box-shadow: 0 0 0 3px rgb(217 164 65 / 0.28)`): focused inputs, with a brass border. Other controls use a 2px brass outline at 2px offset.

### Named Rules
**The No Glow Rule.** No coloured shadows, no glows, no gradients on surfaces. Floating layers get a neutral black shadow; everything else is flat.

## Shapes

Barely softened rectangles. Radii are small and functional: 3px for badges, segmented controls and log wells; 4px for buttons, inputs, notes, savebar and nav links; 6px for framed panels and modals. Full rounds only where the form is a dot or a track: state pins (7px dot), switch track and knob, the brand mark. Borders are always 1px. Hairlines separate; frames are the exception.

## Components

### Page header and tabs
- **Header:** display title in ivory, steel subtitle.
- **Tabs:** a horizontal strip ruled at the bottom, 24px between tabs. Inactive tabs in steel, hover and selected in ivory; the selected tab gets a 2px brass underline that sits on the strip's rule. A tab may carry a small count in attention orange.

### Section title
- Label caps in steel with a hairline beneath; an optional aside on the right in body small, dim steel, sentence case. A spec table directly under a section title shares its rule instead of doubling it.

### Spec table (signature)
- **Row:** a three-column grid (label 120 to 160px | value | action), min 44px tall, hairline below each row.
- **Label:** narrow tracked caps in steel.
- **Value:** ivory, holding a state pin and an optional dim, ellipsised detail (mono for paths).
- **Action:** right-aligned, normally a `link-go`.
- **Compact variant** (side column): two columns (or three for figures), 36px rows, 11px labels; figures right-aligned with a sparkline and a signed delta in ok or fault.

### State pins
- A 7px dot in the current colour followed by its word, 12px semibold. Variants: ok, attention, fault, idle (hollow ring in dim steel), busy (pulsing dot, 1.2s). A pin may stand without a word only inside a note that carries the text.

### Link-go
- Brass, 12px semibold, no underline: an inline cross-reference to another place in the app ("Ändern", "Installieren", "Mehr"). On hover it brightens and its trailing direction mark nudges 2px right. Rendered as a button that calls the router with page, tab and section.

### Buttons
- **Shape:** gently squared (4px), 34px tall, 600 weight, 16px icons.
- **Primary (brass):** brass fill, brass-ink text. One per view (see The One Brass Button Rule). The start button is the large variant: at least 280px wide and 52px tall, the largest object on Start.
- **Secondary:** transparent with a control-edge border, ivory text; hover fills raised panel.
- **Ghost:** transparent, steel text; hover fills raised panel and turns ivory. Used for row actions, retry, Verwerfen.
- **Danger:** transparent, red border at 60% and red text; hover tints red.
- **Sizes:** small (28px, 12px), large (44px, 16px). Disabled at 45% opacity.

### Inputs and selects
- Ink-well background, control-edge border, 4px radius, 36px tall (small: 30px). Hover border dim steel; focus border brass plus the soft brass ring. Selects draw their own chevron, which turns brass on focus. Number and mono inputs use JetBrains Mono.

### Switch
- A 36 by 20px track in ink well with a steel 12px knob. On: brass track, brass-ink knob, slid 16px. Focus draws a brass outline on the track. The label sits right of the track.

### Savebar
- One pattern for unsaved changes: a bar with an attention-orange border (45%) and a faint orange tint, text in ivory with the key word in orange, then the ghost "Verwerfen" and the brass save verb. On Startoptionen it is sticky at the top of the scroll area. A transient "Gespeichert" flash in ok green fades in after a save.

### Note
- A panel-coloured box with a hairline border and 4px radius, steel text, optional leading pin. Attention and fault variants change only the border colour. Used for conflicts, locks and missing prerequisites.

### Empty state
- Centred, 32px vertical padding, ivory title (16px) over steel text and an optional action. Defined in `main.css`; the Spielen page uses the lighter inline `side-empty` line (dim steel, 12px) in the side column instead.

### Segmented control
- Two to three options in a 1px control-edge frame (3px radius) split by inner rules. Narrow-label type, 11px. Selected segment fills raised panel with ivory text. Used for RSI | LUG and 7d | 30d.

### Badges
- Narrow uppercase tags (11px, 0.08em) with a 1px border in the current colour and an 8% tint: ok, neutral, accent (brass, "In Verwendung"), warn, fault.

### Navigation
- Sidebar links in steel, 14px medium, 4px radius, 18px line icons (stroke 1.7). Hover and active fill raised panel and turn ivory; the active icon turns brass. Footer links drop to 12px. The version sits in mono, dim steel.

### Framed panel
- Panel background, hairline border, 6px radius, 24px padding. Reserved for a self-contained interactive module (today: the Tablet & Cockpit module under "Beim Spielen"); tables and lists stay unframed.

## Save vocabulary

Every save button names where the change goes (from the approved concept; product principle "Say where it is saved").

| Button word (de / en) | Meaning | Built on |
|---|---|---|
| *(no button)*, brief "Gespeichert" | Takes effect at once and is remembered | Tablet & Cockpit switch on Start; App settings (built) |
| **Im Profil speichern** / Save to profile, with **Verwerfen** | Start options go into the active launch profile | Startoptionen savebar (built) |
| **In „Profil“ verwenden** / Use in “profile” | Puts a runner straight into the active start profile; asks first if other start options are unsaved, since they get saved too | Wine & DXVK (built) |
| **Ins Spiel schreiben** / Write to game | Changes Star Citizen's own files (USER.cfg, attributes.xml, actionmaps.xml) | Grafik & Leistung, Tastenbelegung, restore backup (pending migration) |
| **Sicherung anlegen** / **Sicherung aktualisieren** | Stores the current game files in the app | Sicherungen (pending migration) |

Rules: unsaved changes always show the savebar and a dot on the Startoptionen tab; unsaved start options are kept as the working state, so leaving the page loses nothing and does not ask (the savebar is waiting on return); switching launch profile with unsaved options asks first ("Verwerfen und wechseln"). Terms: Startprofil (not Launch-Profil), Sicherung (not Profil, for snapshots), Spielversionen, Sprache, Speicherplatz, Wine & DXVK; German uses real umlauts.

## Do's and Don'ts

### Do:
- **Do** build status as spec rows: narrow-caps label, ivory value with a pin and its word, `link-go` to the fix.
- **Do** keep exactly one brass-filled button per view, and use brass otherwise only for selection, focus and in-app links.
- **Do** separate with 1px hairlines (`rule`) on hull; reach for a framed panel only for a self-contained interactive module.
- **Do** write the destination into every save button: "Im Profil speichern", "Ins Spiel schreiben", "Sicherung anlegen"; immediate settings show "Gespeichert" instead of a button.
- **Do** use the new token names (`hull`, `panel`, `ivory`, `steel`, `brass`, `ok`, `attention`, `fault`) in new and migrated CSS, and drop the legacy aliases from each page as it is rebuilt.
- **Do** keep spacing on the 4px steps and text at the 1.2 scale.

### Don't:
- **Don't** use equal glowing cards on navy with a cyan accent, or any glow, gradient or coloured shadow.
- **Don't** put a second brass button in a view, or use brass as a block tint or heading colour.
- **Don't** show a state by colour alone, or hide a state that is not ok.
- **Don't** enlarge one value in a data row to rank it; use weight, case and colour.
- **Don't** set headings or labels in JetBrains Mono.
- **Don't** save silently, or label a button just "Speichern" or "Anwenden" without saying where it goes. The one exception is a single field with its own save, such as the GitHub token, where the field is the destination.
