# `ui_core/assets` — runtime assets

Assets are copied next to every executable by `cmake/IwsAssets.cmake` (TECH §5.8). Only the operator adds binary
assets here (PLAN P0.2).

## Fonts (`fonts/`, TECH §9.2)

| File | Family / weight | Source | License | Present |
|---|---|---|---|---|
| `IBMPlexSans-Regular.ttf` | IBM Plex Sans 400 | github.com/IBM/plex releases | SIL OFL 1.1 | ⬜ |
| `IBMPlexSans-Medium.ttf` | IBM Plex Sans 500 | same | OFL | ⬜ |
| `IBMPlexSans-SemiBold.ttf` | IBM Plex Sans 600 | same | OFL | ⬜ |
| `IBMPlexSans-Bold.ttf` | IBM Plex Sans 700 | same | OFL | ⬜ |
| `IBMPlexMono-Regular.ttf` | IBM Plex Mono 400 | same | OFL | ⬜ |
| `IBMPlexMono-Medium.ttf` | IBM Plex Mono 500 | same | OFL | ⬜ |
| `OFL.txt` | license text | same | — | ⬜ |

The React front end ships Plex only as WOFF/WOFF2 (`@fontsource`), which Dear ImGui cannot load; TTF/OTF files are
required. Until they are present the build copies the fallbacks `_source/imgui/misc/fonts/Roboto-Medium.ttf` (body)
and `Cousine-Regular.ttf` (mono); a system CJK font is merged at run time when available (TECH §9.2).
