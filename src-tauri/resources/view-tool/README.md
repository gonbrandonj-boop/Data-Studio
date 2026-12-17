# Game view tool

The studio bundles the files of this folder with the program (`bundle.resources` in `tauri.conf.json`). Put a built
`native_world_view.exe` here to ship it with the studio; the studio starts it for the 3D map view when Settings names no
other tool (`prefs.view_tool` empty).

The tool is not part of this source. Without it the studio works as usual and the 3D map view is unavailable.
