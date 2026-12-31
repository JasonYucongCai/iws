# `assets/fonts` — operator-provided fonts (TECH 9.2)

Place the IBM Plex TTF files here (operator step P0.2):

- `IBMPlexSans-Regular.ttf`, `IBMPlexSans-Medium.ttf`, `IBMPlexSans-SemiBold.ttf`, `IBMPlexSans-Bold.ttf`
- `IBMPlexMono-Regular.ttf`, `IBMPlexMono-Medium.ttf`
- `OFL.txt` (SIL Open Font License)

Until they are present, `theme::Fonts::load()` falls back to
`_source/imgui/misc/fonts/Roboto-Medium.ttf` (body) and `Cousine-Regular.ttf` (mono), which
`IwsAssets.cmake` copies next to the executables, and logs a one-time warning.
