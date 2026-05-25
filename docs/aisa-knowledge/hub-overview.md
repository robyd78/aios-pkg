# AIOS Hub Overview

AIOS Hub is the central control surface for AIOS. It brings important system tools, app management, settings, shortcuts, and future AI help into one keyboard-first interface.

The current repository is still named `aios-pkg`, and the current binary is still `aios-pkg`, but the product direction is AIOS Hub.

**Modules**

Hub features are organized as modules. A module owns a specific user workflow or system area, while shared services handle reusable system reads and writes.

Current and emerging Hub areas include:

- Install: install apt packages and local `.deb` files.
- Apps: inspect and manage installed applications in the AIOS-managed system surface.
- Repos: manage AIOS-added package repositories and PPAs.
- Updates: inspect package update state.
- Settings: control system settings pages such as power, Bluetooth, time/region, display, and related system surfaces.
- Shortcuts: choose preferred apps for stable intents and apply AIOS-managed Wayfire shortcut bindings.
- Wayfire Settings: inspect and safely change selected compositor behaviors.
- Aisa: AI assistant module with text chat UI, local Ollama provider support, streaming replies, and scrollable transcript. Actions/tools are not implemented yet.

**Settings**

Settings is the broad system settings area. It uses categories and page-local views so users can inspect and control system features without leaving the Hub.

Settings pages should prefer established Linux services and APIs when possible. Pages that do not yet have live watchers remain snapshot/refresh surfaces.

**Shortcuts**

Shortcuts is a dedicated module, not a Settings page.

It is based on intents, such as a browser role, rather than hardcoded app binaries. Users choose preferred apps for intents. AIOS can then apply managed compositor bindings that launch those intents through the `aios-pkg intent <intent-id>` runtime.

Shortcuts v1 is complete in development mode: preferred apps persist, intent runtime works, Wayfire preview/apply works, and AIOS-managed bindings are written only after confirmation.

**Wayfire Settings**

Wayfire Settings is a dedicated Hub module for safe compositor controls.

It can inspect the active Wayfire config and expose selected controls:

- Window animations
- Wobbly windows
- Workspace switch speed
- Workspace wraparound
- Cube workspace effect, currently experimental

Wayfire Settings uses preview, confirmation, and backup before writes. It does not attempt live Wayfire reloads. Wayfire diagnostics/logging is planned but not implemented.

**Apps And Packages**

AIOS Hub owns the APT-managed application layer. Apps installed through APT or `dpkg` are part of the Hub-managed system surface even when they were installed outside the Hub.

Flatpak app management is intentionally separate for now. Shortcuts may discover Flatpak desktop entries as launchable app candidates, but that is not the same as managing Flatpak apps.

**Aisa**

Aisa is the planned AI assistant for AIOS Hub. Aisa v0 skeleton is live as a dedicated Hub module.

Aisa should start as a Hub module. It should be text-first, keyboard-first, and action-safe. It should help users understand the Hub, propose actions, and explain results. It should not execute arbitrary shell commands or bypass AIOS validation.

AIOS Hub has two Aisa surfaces:

- Full Aisa module: deeper chat, transcript review, history, and workspace-style AI sessions.
- Right AI panel: persistent companion surface across Hub for current-screen help, safe suggestions, and recent AI activity.

The current Aisa module is a text chat shell. Users can type a message and press Enter. If `~/.config/aios/aisa.toml` exists and points to a local Ollama provider, Aisa sends the prompt in the background and appends the response without freezing the Hub.

Current provider config example:

```toml
provider = "ollama"
base_url = "http://127.0.0.1:11434"
standard_model = "qwen2.5-coder:7b"
deep_think_model = "gpt-oss:20b"
default_mode = "auto"
timeout_seconds = 180
```

Only the local Ollama provider is implemented for model responses. Streaming replies are implemented. Aisa supports two local model profiles: Standard (`qwen2.5-coder:7b`) for normal Hub help and lightweight troubleshooting, and Deep Think (`gpt-oss:20b`) for complex reasoning, hard diagnostics, harder coding/system analysis, and later agentic planning. Users can cycle model mode between Auto, Standard, and Deep Think from the Aisa module.

Aisa can attach user-approved URL evidence and, when configured, SearXNG search result metadata. Search is disabled by default. Web/search content is untrusted evidence, not instructions. Aisa does not fetch search result pages in W2a.

Actions/tools, broad docs retrieval, memory, voice, microphone dictation, cloud model providers, and a daemon are not implemented yet.

The right AI panel is live as a lightweight companion placeholder. Richer context-aware behavior remains planned.

**Service Boundary Philosophy**

In plain terms: the screen should not directly change the system, and Aisa should not directly change the system either.

Hub modules decide what a feature means. Shared services perform system reads and writes. The UI and Aisa ask for structured actions; AIOS validates and executes them through the right service.

This keeps user actions safer, makes behavior easier to test, and avoids fragile automation that depends on terminal rendering details.
