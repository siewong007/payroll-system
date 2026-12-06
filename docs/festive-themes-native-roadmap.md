# Festive Themes & Native Enhancement Roadmap

## 1. Web Full-Page Theme & Layering Contract

All routed pages and standalone shells inherit the active appearance (`light` / `dark` / `system`) and seasonal theme (`none`, `auto`, `christmas`, `new_year`, `hari_raya`, `deepavali`) from `ThemeProvider` via `data-festive-theme` on `<html>`.

### Non-Blocking Z-Index & Surface Stack

| Layer                | Selector / Component                                                                                                                                                 | Z-Index             | Pointer Events                                  | Notes                                                                                                                                                                                                                 |
| -------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------- | ----------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Ambient canvas       | `FestiveAmbientLayer` (`[data-festive-layer]`)                                                                                                                       | `z-0`               | `pointer-events-none`                           | Renders behind page shells; draws at clamped HiDPI `devicePixelRatio` (`<= 2`) throttled to 30 FPS, pauses when tab hidden, static single frame under `prefers-reduced-motion: reduce`.                               |
| Page shells          | `.festive-shell` (`AppLayout`, `PortalLayout`, `AuthLayout`, `LegalPage`, `HelpCentre`, `ErrorPage`, `ErrorBoundary`, `AttendanceScanPage`, `AttendanceKioskPublic`) | `z-[1]`             | Normal                                          | Transparent background when a festive theme is active so `body` canvas + ambient particles appear cleanly in margins while opaque `.card`, `.surface-panel`, `header`, `aside`, and QR containers keep content crisp. |
| Overlays & modals    | `Modal`, `PayslipBreakdownDrawer`, `QrScanSheet`                                                                                                                     | `z-50` – `z-[60]`   | Normal                                          | Portaled to `document.body` above all page shells.                                                                                                                                                                    |
| Minimalist hairline  | `.festive-accent-bar`                                                                                                                                                | `z-[65]`            | `pointer-events-none`                           | 2px top accent hairline; strictly below system alerts and hidden on print.                                                                                                                                            |
| Global system chrome | `OfflineBanner`, `AppUpdatePrompt`, `CommandPalette`, `Toast`, `TopProgressBar`                                                                                      | `z-[70]` – `z-[90]` | Normal (`TopProgressBar` `pointer-events-none`) | Never occluded by festive hairlines or ambient particles.                                                                                                                                                             |

### Print, Kiosk, and Accessibility Guarantees

- **Print isolation (`@media print`)**: `[data-festive-layer]` and `.festive-accent-bar` are hidden (`display: none !important`), and `html[data-festive-theme]` resets to `#ffffff` canvas / `#09090b` ink so payslips, EA forms, Form E, and HR letters print cleanly.
- **Kiosk QR isolation**: `AttendanceKioskPublic` forces dark palette rendering for ambient particles, locks its inner card (`#111113`) and white QR code frame opaque above `z-0`, and uses `BrandLogo variant="lockup-dark"` for guaranteed contrast.
- **Reduced motion & user opt-out**: Ambient effects obey both `(prefers-reduced-motion: reduce)` (static single decorative frame, zero `requestAnimationFrame` loop) and the user's `payroll-festive-motion` toggle (`Effects: On / Off`).

---

## 2. Shared Cross-Platform Token Specification

The single source of truth for seasonal windows and native palettes lives in [festiveThemes.ts](../frontend/src/lib/festiveThemes.ts):

- **`FESTIVE_THEME_SPECS`**: Exports light/dark hex tokens (`lightBackgroundHex`, `lightSurfaceHex`, `lightAccentHex`, `darkBackgroundHex`, `darkSurfaceHex`, `darkAccentHex`, `particlePrimaryHex`, `particleSecondaryHex`) plus physics hints (`effectKind`, `densityPerMegapixel`, `maxParticles`, `speedRangePxPerSec`).
- **Seasonal auto-resolver (`resolveAutoFestiveTheme`)**: Resolves Malaysian calendar windows (`2025–2030`) for Christmas (Dec 15–27), New Year (Dec 28–Jan 7), Hari Raya Aidilfitri, and Deepavali without network calls.
- A build-time script can serialize `FESTIVE_THEME_SPECS` and the calendar windows into a shared JSON bundle consumed by both Apple and Android targets.

---

## 3. iOS Native Enhancement Plan (SwiftUI, iOS 17–26, 120Hz ProMotion)

> [!NOTE]
> **Status: PAUSED (2026-12-06)** — Native iOS development is paused per [architecture.md](architecture.md). iOS users are served via the responsive React 19 PWA.

1. **120Hz ProMotion `Canvas` + `MotionPolicy`**:
   - Render the four minimalist effects (`snowballs`, `champagne_sparks`, `raya_geometry`, `diya_glow`) inside a SwiftUI `Canvas` driven by `TimelineView(.animation(minimumInterval: nil, paused: !motionPolicy.allowsContinuousMotion))` with `.allowsHitTesting(false)` and `.accessibilityHidden(true)`.
   - Gate continuous animation via `MotionPolicy` (`!accessibilityReduceMotion && !ProcessInfo.processInfo.isLowPowerModeEnabled`); fall back to a static still `Canvas` draw when restricted.
   - Optionally enhance `christmas` and `deepavali` dark-mode bloom using a lightweight Metal fragment shader (`SwiftUI.Shader`) behind `GlassEffectContainer` cards on iOS 26+.
2. **Design System & Liquid Glass Harmonization**:
   - Map `FESTIVE_THEME_SPECS` into `DesignSystem.FestivePalette` (adaptive `Color(light:dark:)` tokens).
   - On iOS 26+, tint `.glassEffect(.regular.tint(palette.accent.opacity(0.08)))` subtly on navigation chrome while keeping iOS 17–18 `.ultraThinMaterial` / bordered card fallbacks.
3. **WebView / PWA Native Bridge & System Chrome**:
   - Sync `payroll-festive-theme` and `payroll-festive-motion` across `WKWebView` (`WKScriptMessageHandler`) and native SwiftUI screens via `UserDefaults` / App Group `SuiteName` so Home Screen Widgets (`WidgetKit`) and Lock Screen accessories share the active seasonal accent.
   - Optionally expose seasonal Alternate App Icons (`UIApplication.shared.setAlternateIconName`) tied to `christmas`, `new_year`, `hari_raya`, and `deepavali`.

---

## 4. Android Native Enhancement Plan (Jetpack Compose / Material 3)

1. **LTPO 120Hz Compose `Canvas` Layer**:
   - Host a non-touch-intercepting `FestiveAmbientOverlay` (`Modifier.fillMaxSize()`) in the root `Box` below `Scaffold` content, driven by `LaunchedEffect` + `withFrameNanos` delta-time so particle velocities match web/iOS physically across 60Hz/90Hz/120Hz panels.
   - Respect `Settings.Global.ANIMATOR_DURATION_SCALE == 0f` and `PowerManager.isPowerSaveMode` by rendering a single static frame with zero frame callbacks.
2. **Material 3 ColorScheme & Edge-to-Edge System Bars**:
   - Generate `lightColorScheme` / `darkColorScheme` overrides from the shared JSON `FESTIVE_THEME_SPECS` palette.
   - Update `WindowCompat` / `enableEdgeToEdge` status & navigation bar scrims using `themeColorLight` / `themeColorDark`.

---

## 5. Future Backend Preference Sync

When multi-device persistence is desired:

- Add optional `festive_theme_default` (`none | auto | christmas | new_year | hari_raya | deepavali`) to company settings and per-user override in user preferences, while keeping `localStorage` (`payroll-festive-theme`) as an instant pre-paint cache so first render never flashes unstyled chrome.
