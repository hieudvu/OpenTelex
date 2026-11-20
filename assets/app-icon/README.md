# App icon — "Mũ nổi"

Final icon: ink "ô" on ivory, gold circumflex tilted 8° and optically centred.
Design source: `docs/redesign/icons/round3-a.svg` (earlier versions: `round3-a-v1.svg`, `round3-a-v2.svg`).

| File | Used on | Notes |
|---|---|---|
| `OpenTelex.icon/` | macOS 26, 27 (Liquid Glass) | Icon Composer bundle. Fill = ivory gradient; layers `hat.svg` (glass) and `o.svg`, drawn full-bleed (the system owns the squircle, glass, shadow, Dark / Tinted / Clear). Open in Xcode ▸ Open Developer Tool ▸ Icon Composer to tweak appearances. |
| `legacy.svg` | macOS 15 | Pre-baked squircle with transparent corners and the 824/1024 body inset, faked depth. Rendered into `OpenTelexLegacy.icns`. |
| `Assets.xcassets/MenuBarVi`, `MenuBarEn` | Menu bar (all versions) | Template SVGs (`template-rendering-intent: template`), 24×18, plain paths, no text or masks (so CoreSVG renders them). Vietnamese = filled rounded box with "Vi" knocked out; English = outlined box with "En". |
| `build/` | generated, committed | `Assets.car` (layered icon with Aqua / DarkAqua / Tintable stacks + menu-bar vectors), `OpenTelexLegacy.icns`, `OpenTelex-actool.icns` (actool's own flattened fallback, for reference). |

Rebuild: `scripts/build-app-icons.sh` (needs Xcode 26+ `actool`, Pillow, and Chrome/Edge for SVG rendering).

App target wiring:
- Ship `build/Assets.car` and `build/OpenTelexLegacy.icns` as resources (or add `OpenTelex.icon` + `Assets.xcassets` to the target and let Xcode compile them).
- `Info.plist`: `CFBundleIconName = OpenTelex` (macOS 26+), `CFBundleIconFile = OpenTelexLegacy` (macOS 15).
- `LSMinimumSystemVersion = 15.0`.
- Status item: `NSImage(named: "MenuBarVi")` / `"MenuBarEn"`, `isTemplate = true`.
