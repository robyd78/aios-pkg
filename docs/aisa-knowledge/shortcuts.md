# Shortcuts And Intents

Shortcuts is a dedicated AIOS Hub module, not a Settings page.

Shortcuts is based on stable intents instead of hardcoded application binaries. An intent is a role such as browser or terminal. The user chooses a preferred app for an intent, and AIOS stores that preference.

Shortcuts v1 is complete in development mode:

- preferred apps persist
- the intent runtime can launch saved preferred apps
- Wayfire shortcut preview and conflict detection are implemented
- AIOS-managed Wayfire shortcut bindings can be applied after confirmation
- writes create backups and do not attempt a live Wayfire reload

The runtime command shape is `aios-pkg intent <intent-id>`. Wayfire bindings should call the intent runtime instead of binding directly to raw desktop-entry commands.

AIOS only writes AIOS-managed shortcut keys. Shortcut recording, arbitrary binding editing, conflict override, and live compositor reload remain deferred.
