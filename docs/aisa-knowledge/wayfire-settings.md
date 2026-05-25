# Wayfire Settings

Wayfire Settings is a dedicated AIOS Hub module for safe compositor controls.

It reads the active Wayfire config through AIOS service code and presents selected user-facing controls instead of a raw config editor.

Current controls include:

- Window animations On/Off
- Wobbly windows On/Off
- Workspace switch speed presets
- Workspace wraparound On/Off
- Cube workspace effect On/Off, currently experimental

Wayfire Settings uses preview, confirmation, and timestamped backups before writes. It preserves unrelated config text and does not attempt a live Wayfire reload.

Plugin toggles preserve AIOS preferred known-good plugin order. Cube remains experimental because graphics artifacts were observed during toggle testing and the root cause is not proven.

Wayfire diagnostics and log capture are planned but not implemented. Current sessions may start Wayfire through greetd with stdout/stderr going to the tty instead of journald.
