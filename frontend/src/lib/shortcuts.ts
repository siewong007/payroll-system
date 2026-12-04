type Listener = () => void;

const shortcutsModalListeners = new Set<Listener>();
const sidebarToggleListeners = new Set<Listener>();

export function isApplePlatform(): boolean {
  if (typeof navigator === 'undefined') return false;
  const platform =
    (navigator as Navigator & { userAgentData?: { platform?: string } }).userAgentData?.platform ??
    navigator.platform ??
    navigator.userAgent ??
    '';
  return /mac|iphone|ipad|ipod/i.test(platform);
}

export function modKeyLabel(): string {
  return isApplePlatform() ? '⌘' : 'Ctrl ';
}

export function searchShortcutLabel(): string {
  return isApplePlatform() ? '⌘K' : 'Ctrl K';
}

export function saveShortcutLabel(): string {
  return isApplePlatform() ? '⌘S' : 'Ctrl S';
}

export function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';
}

export function openShortcutsModal(): void {
  shortcutsModalListeners.forEach((fn) => fn());
}

export function subscribeShortcutsModal(listener: Listener): () => void {
  shortcutsModalListeners.add(listener);
  return () => {
    shortcutsModalListeners.delete(listener);
  };
}

export function toggleSidebarCollapsed(): void {
  sidebarToggleListeners.forEach((fn) => fn());
}

export function subscribeSidebarToggle(listener: Listener): () => void {
  sidebarToggleListeners.add(listener);
  return () => {
    sidebarToggleListeners.delete(listener);
  };
}
