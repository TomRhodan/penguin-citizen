/* Dev-only stand-in for @tauri-apps/api/app (see core.js). */
import { version } from '../../package.json';

export async function getVersion() { return version; }
export async function getName() { return 'Penguin Citizen'; }
