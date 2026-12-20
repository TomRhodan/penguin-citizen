---
version: 1
slug: "src-index-html"
primary_target: "src/index.html"
related_targets: []
---

## Scope

Whole desktop app shell plus every page (Operate mode). First surface: Spielen › Start. Structure is fixed by `docs/superpowers/specs/2026-12-20-ui-redesign-concept.md` (approved 2026-12-20).

Audience: Star Citizen players on Linux, everyday tier first, experts one level down. Task: see readiness, start the game, run tablet/cockpit; occasional tuning and repair.

## Direction contract

THESIS: Every screen is a ship's data sheet: the game's readiness is a specification table you can act on, row by row. Refuses the launcher default of equal glowing cards on navy with a cyan accent.

OWN-WORLD: Hull black ground (#101318), a second panel layer (#171b22) for sidebar and tables, ivory ink (#ebe7df), steel grey secondary (#9aa3ad), hairline rules (#2a313b) instead of card frames. Brass (#d9a441) is the only accent: primary action, selection, focus. State colours sit on top only where they mean something: teal-green ok, signal orange attention, red fault, always with a label. Archivo for everything; Archivo Narrow in tracked caps for spec labels; JetBrains Mono only for paths, versions, env vars. Tabular numerals.

STORY: The player opens the app, reads one table that says the game, runner, translation, shader cache and servers are ready (or which row is not and what fixes it), presses the one brass button, and finds tablet and cockpit right below. Deeper work sits in clearly named places with one save rule.

FIRST VIEWPORT: Left a 224px panel-layer sidebar: wordmark, five destinations (Spielen, Spielversionen, Wine & DXVK, Hilfe & Diagnose, Einstellungen), Info and version at the foot. Main: title "Spielen" with tabs Start | Startprofile | Startoptionen. Start tab, two columns 2:1. Left: launch-profile select with saved state, then the single brass "Star Citizen starten" button (largest object on screen), then the readiness spec table (label in narrow caps | value | state | action link), then "Beim Spielen" (tablet switch, setup, cockpit, devices), then a collapsed start log. Right: news (RSI | LUG), server status rows, community figures as a small spec table.

FORM: Schiffsprospekt (manufacturer brochure / spec sheet), IMPECCABLE'S PICK, position 1 of the grounded list; seed:c985eb5ce0321b9b. Raises kept: one element owns the field (single brass target per screen); data rows at one size, rank by weight and case; dense hairline modules for expert areas; states noted in a fixed cell, never hidden; strict 8px grid; no ornament, no glow.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
