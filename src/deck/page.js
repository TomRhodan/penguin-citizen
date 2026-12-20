/*
 * Penguin Citizen - Remote Deck page grid
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 *
 * Builds the grid children of one layout page (group frames and blocks).
 * DOM only through `document.createElement`, no module state: app.js passes
 * the block factory and registers the block nodes it gets back.
 */

/** Fields of the mode selectors; their group leads the page on phones. */
export const MODE_FIELDS = Object.freeze(['master_mode', 'operator_mode']);

/** Whether `block` lies fully inside `group` (the layout validates: inside one or outside all). */
export function inGroup(block, group) {
  return (
    block.x >= group.x && block.y >= group.y &&
    block.x + block.w <= group.x + group.w && block.y + block.h <= group.y + group.h
  );
}

const isModeBlock = (block) => MODE_FIELDS.includes(block.props?.field);

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

/**
 * The grid children of `page`: one `div.deck-group` frame per group (placed by
 * `--col/--row/--w/--h`, with its title) holding its blocks, which are placed
 * relative to the group and get `.in-group`; then the ungrouped blocks. Order
 * is reading order (row, then column) so the phone reflow keeps it.
 *
 * The child holding the mode selectors (master/operator mode) gets
 * `data-modes="true"`: in portrait the CSS orders it first, so the mode
 * buttons sit in the same place on every page. Landscape places every child
 * explicitly, so it is unaffected.
 *
 * `deps`: `{ createBlock(block) -> node, register(block, node), t }`.
 */
export function buildPage(page, { createBlock, register, t }) {
  const byPos = (a, b) => a.y - b.y || a.x - b.x;
  const groups = [...(page.groups || [])].sort(byPos);
  const blockNode = (block, group) => {
    const node = createBlock(block);
    register(block, node);
    if (group) {
      node.classList.add('in-group');
      node.style.setProperty('--col', String(block.x - group.x + 1));
      node.style.setProperty('--row', String(block.y - group.y + 1));
    }
    return node;
  };
  const blocks = [...page.blocks].sort(byPos);
  const items = groups.map((group) => {
    const frame = el('div', 'deck-group');
    frame.style.setProperty('--col', String(group.x + 1));
    frame.style.setProperty('--row', String(group.y + 1));
    frame.style.setProperty('--w', String(group.w));
    frame.style.setProperty('--h', String(group.h));
    frame.dataset.title = group.title_key;
    frame.append(el('span', 'deck-group__title', t(group.title_key)));
    const inside = blocks.filter((block) => inGroup(block, group));
    for (const block of inside) frame.append(blockNode(block, group));
    if (inside.some(isModeBlock)) frame.dataset.modes = 'true';
    return { node: frame, at: group };
  });
  for (const block of blocks) {
    if (groups.some((g) => inGroup(block, g))) continue;
    const node = blockNode(block, null);
    if (isModeBlock(block)) node.dataset.modes = 'true';
    items.push({ node, at: block });
  }
  return items.sort((a, b) => byPos(a.at, b.at)).map((i) => i.node);
}
