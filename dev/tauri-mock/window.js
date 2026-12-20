/* Dev-only stand-in for @tauri-apps/api/window (see core.js). */
const win = {
  minimize: async () => {}, maximize: async () => {}, unmaximize: async () => {},
  toggleMaximize: async () => {}, close: async () => {}, isMaximized: async () => false,
  onResized: async () => () => {}, onMoved: async () => () => {}, setFocus: async () => {},
  startDragging: async () => {}, listen: async () => () => {}, setSize: async () => {},
};
export function getCurrentWindow() { return win; }
