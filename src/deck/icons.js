/*
 * Penguin Citizen - Remote Deck icons
 *
 * Outline icons from Tabler Icons 3.60.0 (https://tabler.io/icons), only the
 * ones the deck uses, as SVG path data (24x24 viewBox, stroke-based).
 *
 * MIT License
 *
 * Copyright (c) 2020-2026 Paweł Kuna
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE.
 */

/** Tabler icon name -> path data. */
export const ICONS = {
  "gauge": "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0 M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0 M13.41 10.59l2.59 -2.59 M7 12a5 5 0 0 1 5 -5",
  "shield": "M12 3a12 12 0 0 0 8.5 3a12 12 0 0 1 -8.5 15a12 12 0 0 1 -8.5 -15a12 12 0 0 0 8.5 -3",
  "rocket": "M4 13a8 8 0 0 1 7 7a6 6 0 0 0 3 -5a9 9 0 0 0 6 -8a3 3 0 0 0 -3 -3a9 9 0 0 0 -8 6a6 6 0 0 0 -5 3 M7 14a6 6 0 0 0 -3 6a6 6 0 0 0 6 -3 M14 9a1 1 0 1 0 2 0a1 1 0 1 0 -2 0",
  "gas-station": "M14 11h1a2 2 0 0 1 2 2v3a1.5 1.5 0 0 0 3 0v-7l-3 -3 M4 20v-14a2 2 0 0 1 2 -2h6a2 2 0 0 1 2 2v14 M3 20l12 0 M18 7v1a1 1 0 0 0 1 1h1 M4 11l10 0",
  "atom": "M12 12v.01 M19.071 4.929c-1.562 -1.562 -6 .337 -9.9 4.243c-3.905 3.905 -5.804 8.337 -4.242 9.9c1.562 1.561 6 -.338 9.9 -4.244c3.905 -3.905 5.804 -8.337 4.242 -9.9 M4.929 4.929c-1.562 1.562 .337 6 4.243 9.9c3.905 3.905 8.337 5.804 9.9 4.242c1.561 -1.562 -.338 -6 -4.244 -9.9c-3.905 -3.905 -8.337 -5.804 -9.9 -4.242",
  "switch-horizontal": "M16 3l4 4l-4 4 M10 7l10 0 M8 13l-4 4l4 4 M4 17l9 0",
  "arrow-bar-to-down": "M4 20l16 0 M12 14l0 -10 M12 14l4 -4 M12 14l-4 -4",
  "bulb": "M3 12h1m8 -9v1m8 8h1m-15.4 -6.4l.7 .7m12.1 -.7l-.7 .7 M9 16a5 5 0 1 1 6 0a3.5 3.5 0 0 0 -1 3a2 2 0 0 1 -4 0a3.5 3.5 0 0 0 -1 -3 M9.7 17l4.6 0",
  "eye": "M10 12a2 2 0 1 0 4 0a2 2 0 0 0 -4 0 M21 12c-2.4 4 -5.4 6 -9 6c-3.6 0 -6.6 -2 -9 -6c2.4 -4 5.4 -6 9 -6c3.6 0 6.6 2 9 6",
  "link": "M9 15l6 -6 M11 6l.463 -.536a5 5 0 0 1 7.071 7.072l-.534 .464 M13 18l-.397 .534a5.068 5.068 0 0 1 -7.127 0a4.972 4.972 0 0 1 0 -7.071l.524 -.463",
  "power": "M7 6a7.75 7.75 0 1 0 10 0 M12 4l0 8",
  "radar": "M21 12h-8a1 1 0 1 0 -1 1v8a9 9 0 0 0 9 -9 M16 9a5 5 0 1 0 -7 7 M20.486 9a9 9 0 1 0 -11.482 11.495",
  "headset": "M4 14v-3a8 8 0 1 1 16 0v3 M18 19c0 1.657 -2.686 3 -6 3 M4 14a2 2 0 0 1 2 -2h1a2 2 0 0 1 2 2v3a2 2 0 0 1 -2 2h-1a2 2 0 0 1 -2 -2v-3 M15 14a2 2 0 0 1 2 -2h1a2 2 0 0 1 2 2v3a2 2 0 0 1 -2 2h-1a2 2 0 0 1 -2 -2v-3",
  "door-exit": "M13 12v.01 M3 21h18 M5 21v-16a2 2 0 0 1 2 -2h7.5m2.5 10.5v7.5 M14 7h7m-3 -3l3 3l-3 3",
  "door": "M14 12v.01 M3 21h18 M6 21v-16a2 2 0 0 1 2 -2h8a2 2 0 0 1 2 2v16",
  "lock": "M5 13a2 2 0 0 1 2 -2h10a2 2 0 0 1 2 2v6a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-6 M11 16a1 1 0 1 0 2 0a1 1 0 0 0 -2 0 M8 11v-4a4 4 0 1 1 8 0v4",
  "crosshair": "M4 8v-2a2 2 0 0 1 2 -2h2 M4 16v2a2 2 0 0 0 2 2h2 M16 4h2a2 2 0 0 1 2 2v2 M16 20h2a2 2 0 0 0 2 -2v-2 M9 12l6 0 M12 9l0 6",
  "target": "M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0 M7 12a5 5 0 1 0 10 0a5 5 0 1 0 -10 0 M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0",
  "adjustments": "M4 10a2 2 0 1 0 4 0a2 2 0 0 0 -4 0 M6 4v4 M6 12v8 M10 16a2 2 0 1 0 4 0a2 2 0 0 0 -4 0 M12 4v10 M12 18v2 M16 7a2 2 0 1 0 4 0a2 2 0 0 0 -4 0 M18 4v1 M18 9v11",
  "heart": "M19.5 12.572l-7.5 7.428l-7.5 -7.428a5 5 0 1 1 7.5 -6.566a5 5 0 1 1 7.5 6.572",
  "heartbeat": "M19.5 13.572l-7.5 7.428l-2.896 -2.868m-6.117 -8.104a5 5 0 0 1 9.013 -3.022a5 5 0 1 1 7.5 6.572 M3 13h2l2 3l2 -6l1 3h3",
  "wind": "M5 8h8.5a2.5 2.5 0 1 0 -2.34 -3.24 M3 12h15.5a2.5 2.5 0 1 1 -2.34 3.24 M4 16h5.5a2.5 2.5 0 1 1 -2.34 3.24",
  "temperature": "M10 13.5a4 4 0 1 0 4 0v-8.5a2 2 0 0 0 -4 0v8.5 M10 9l4 0",
  "droplet": "M7.502 19.423c2.602 2.105 6.395 2.105 8.996 0c2.602 -2.105 3.262 -5.708 1.566 -8.546l-4.89 -7.26c-.42 -.625 -1.287 -.803 -1.936 -.397a1.376 1.376 0 0 0 -.41 .397l-4.893 7.26c-1.695 2.838 -1.035 6.441 1.567 8.546",
  "map-pin": "M9 11a3 3 0 1 0 6 0a3 3 0 0 0 -6 0 M17.657 16.657l-4.243 4.243a2 2 0 0 1 -2.827 0l-4.244 -4.243a8 8 0 1 1 11.314 0",
  "coin": "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0 M14.8 9a2 2 0 0 0 -1.8 -1h-2a2 2 0 1 0 0 4h2a2 2 0 1 1 0 4h-2a2 2 0 0 1 -1.8 -1 M12 7v10",
  "helmet": "M12 4a9 9 0 0 1 5.656 16h-11.312a9 9 0 0 1 5.656 -16 M20 9h-8.8a1 1 0 0 0 -.968 1.246c.507 2 1.596 3.418 3.268 4.254c2 1 4.333 1.5 7 1.5",
  "backpack": "M5 18v-6a6 6 0 0 1 6 -6h2a6 6 0 0 1 6 6v6a3 3 0 0 1 -3 3h-8a3 3 0 0 1 -3 -3 M10 6v-1a2 2 0 1 1 4 0v1 M9 21v-4a2 2 0 0 1 2 -2h2a2 2 0 0 1 2 2v4 M11 10h2",
  "flask": "M9 3l6 0 M10 9l4 0 M10 3v6l-4 11a.7 .7 0 0 0 .5 1h11a.7 .7 0 0 0 .5 -1l-4 -11v-6",
  "magnet": "M4 13v-8a2 2 0 0 1 2 -2h1a2 2 0 0 1 2 2v8a2 2 0 0 0 6 0v-8a2 2 0 0 1 2 -2h1a2 2 0 0 1 2 2v8a8 8 0 0 1 -16 0 M4 8l5 0 M15 8l4 0",
  "zoom-in": "M3 10a7 7 0 1 0 14 0a7 7 0 1 0 -14 0 M7 10l6 0 M10 7l0 6 M21 21l-6 -6",
  "zoom-out": "M3 10a7 7 0 1 0 14 0a7 7 0 1 0 -14 0 M7 10l6 0 M21 21l-6 -6",
  "maximize": "M4 8v-2a2 2 0 0 1 2 -2h2 M4 16v2a2 2 0 0 0 2 2h2 M16 4h2a2 2 0 0 1 2 2v2 M16 20h2a2 2 0 0 0 2 -2v-2",
  "wifi-off": "M12 18l.01 0 M9.172 15.172a4 4 0 0 1 5.656 0 M6.343 12.343a7.963 7.963 0 0 1 3.864 -2.14m4.163 .155a7.965 7.965 0 0 1 3.287 2 M3.515 9.515a12 12 0 0 1 3.544 -2.455m3.101 -.92a12 12 0 0 1 10.325 3.374 M3 3l18 18",
};

/*
 * Penguin Citizen icons: our own drawings for deck functions Tabler has no
 * fitting icon for. Same grid and stroke style as Tabler (24x24 viewBox,
 * stroke only, round caps and joins; the deck draws them at stroke 1.8).
 * Drawn from scratch for Penguin Citizen; no game art traced.
 * Licensed with the rest of Penguin Citizen (GPL-3.0-or-later).
 */
const OWN_ICONS = {
  // VTOL: wing seen from the front, both thrusters pointing down.
  "pc-vtol": "M3 8h18 M8 5h8l3 3 M8 5l-3 3 M7 11v8 M4.5 16.5l2.5 2.5l2.5 -2.5 M17 11v8 M14.5 16.5l2.5 2.5l2.5 -2.5",
  // Cruise control: half gauge, needle held at a fixed mark, hold bar below.
  "pc-cruise": "M4.2 17a8 8 0 1 1 15.6 0 M12 14l3.5 -4.5 M11 14a1 1 0 1 0 2 0a1 1 0 1 0 -2 0 M7 20h10",
  // mobiGlas: a wrist device with its band and two text lines.
  "pc-mobiglas": "M8 3v4 M16 3v4 M8 17v4 M16 17v4 M6 7h12a1 1 0 0 1 1 1v8a1 1 0 0 1 -1 1h-12a1 1 0 0 1 -1 -1v-8a1 1 0 0 1 1 -1 M9 11h6 M9 14h4",
  // Visor wipe: helmet visor with a wiper blade swept across it.
  "pc-visor": "M3 12a9 7 0 0 1 18 0v1a4 4 0 0 1 -4 4h-10a4 4 0 0 1 -4 -4z M12 17l-5 -6 M7.5 9.5a6 6 0 0 1 9 0",
  // Starmap: a ringed planet and a star.
  "pc-starmap": "M7 13a5 5 0 1 0 10 0a5 5 0 1 0 -10 0 M3 16c-.8 -1.6 3.4 -4.5 9 -6s9.6 -.9 9 .9 M18 3v3 M16.5 4.5h3",
  // Jettison cargo: a crate and an arrow leaving it.
  "pc-jettison": "M3 10h12v10h-12z M3 15h12 M15 9l6 -6 M16 3h5v5",
  // Mining laser: an emitter head and its beam.
  "pc-laser": "M3 21l5 -5 M6 14l4 4 M8 12l5 -5l4 4l-5 5z M17 3l-1 2 M21 7l-2 1 M20.5 3.5l-2 2",
  // Gravity: a weight arrow onto the ground.
  "pc-gravity": "M12 3v12 M8 11l4 4l4 -4 M5 20h14",
};
Object.assign(ICONS, OWN_ICONS);

/** Icon per block label (`deck.block.<name>`). Blocks without one show text only. */
const BLOCK_ICONS = {
  speed: 'gauge', pressure: 'gauge',
  shields: 'shield', pwr_shields: 'shield', armistice_zone: 'shield',
  hull: 'rocket', veh_name: 'rocket', flight_ready: 'rocket',
  h2_fuel: 'gas-station', refuel_mode: 'gas-station',
  qt_fuel: 'atom', quantum_mode: 'atom',
  master_mode: 'switch-horizontal', operator_mode: 'adjustments',
  gear: 'arrow-bar-to-down',
  lights: 'bulb', flashlight: 'bulb',
  light_amp: 'eye', ifcs_coupled: 'link',
  vtol: 'pc-vtol', ifcs_cruise: 'pc-cruise',
  mobiglas: 'pc-mobiglas', visor_wipe: 'pc-visor', starmap: 'pc-starmap',
  jettison_volatile: 'pc-jettison', laser_type: 'pc-laser', gravity: 'pc-gravity',
  pwr_all: 'power', pwr_engines: 'power', pwr_weapons: 'power',
  ping: 'radar', scan: 'radar',
  atc_request: 'headset',
  emergency_exit: 'door-exit', doors_open: 'door', doors_lock: 'lock', portlocks: 'lock',
  wpn_gimbal: 'crosshair', salvage_gimbal: 'crosshair',
  remote_turret_1: 'target', remote_turret_2: 'target', remote_turret_3: 'target',
  modifiers_left: 'adjustments', modifiers_right: 'adjustments', modifiers_structural: 'adjustments',
  health: 'heart', heart_rate: 'heartbeat',
  oxygen: 'wind', breathable: 'wind',
  body_temp: 'temperature', ext_temp: 'temperature',
  thirst: 'droplet', location: 'map-pin', uec: 'coin',
  helmet: 'helmet', inventory: 'backpack',
  consumable_1: 'flask', consumable_2: 'flask', consumable_3: 'flask', permanent_modifier: 'flask',
  tractor_closer: 'magnet', tractor_farther: 'magnet',
  scan_focus_up: 'zoom-in', scan_focus_down: 'zoom-out',
  beam_spacing_up: 'zoom-in', beam_spacing_down: 'zoom-out',
};

/** Tabler icon name for a block label key, or `null`. */
export function blockIcon(labelKey) {
  const name = String(labelKey || '').split('.').pop();
  return BLOCK_ICONS[name] || null;
}

const SVG_NS = 'http://www.w3.org/2000/svg';

/** An `<svg>` element for icon `name` (no innerHTML, CSP-safe). */
export function iconSvg(name, className = 'deck-icon') {
  const d = ICONS[name];
  if (!d) return null;
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '2');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('class', className);
  const path = document.createElementNS(SVG_NS, 'path');
  path.setAttribute('d', d);
  svg.append(path);
  return svg;
}
