# AIOS-PKG 1SOT (One Source of Truth)

**Direction Update**
- Product direction: AIOS Hub.
- Repository reality: this repo remains `aios-pkg`, the binary remains `aios-pkg`, and current technical identifiers stay unchanged unless a concrete migration requires otherwise.
- Interpretation: AIOS Hub is the product direction for this repository; `aios-pkg` is still the current codebase and shipping installer entry point.

**Purpose**
- `aios-pkg` currently ships as a TUI installer and system package-management surface for AIOS.
- It supports apt package-name installs and local `.deb` installs, plus PPA management for AIOS-added repositories.
- It is the system-level package manager surface in AIOS.
- User-facing framing may describe Package Manager as an advanced surface, but it should still remain usable by beginners.
- The longer-term product direction is AIOS Hub: a modular, search-first central control application for AIOS, not only a package installer.

**Role in AIOS**
- `aios-pkg` is a core system component.
- It defines the canonical install path in AIOS.
- It owns the advanced managed install surface of AIOS.
- APT/`.deb` is the canonical current install domain.
- Other non-Flatpak install types such as AppImage, tarball, and Wine remain valid future territory for `aios-pkg` if they are treated as real managed installs.
- Real managed installs require organized lifecycle ownership: install records, uninstall path, and clear metadata/provenance where possible.
- Pro users may still do everything directly in Ghostty or any other terminal if they prefer.
- Beginner-friendly access to large Flatpak app catalogs is intentionally separate from `aios-pkg` for now.
- Other tools (GUI, Yazi, AI layer) are clients, not replacements.

**Integration Model**
- `aios-pkg` is a standalone CLI/TUI tool.
- Direct invocation: `aios-pkg [file.deb]` or no-argument package-name mode.
- External tools may call it, but this repo does not depend on Yazi.
- Integration is environment-dependent and not required.

**Environments**
- Dev Environment (Dell XPS): full dependencies installed, used for development and debugging.
- Target Environment (AIOS system): minimal or controlled dependencies, `aios-pkg` must function standalone.
- Rule: `aios-pkg` must always work in the minimal target environment.

**Current Invocation Modes**
- CLI invocation via `aios-pkg`.
- File-based `.deb` install via `aios-pkg <path.deb>`.
- Package-name install via no-argument mode.
- External caller invocation (e.g., Yazi in another repo).

**Current Architecture**
- Entry point: `src/main.rs` parses an optional file argument and starts the TUI.
- TUI loop: `src/ui.rs` renders the installer UI and dispatches input events to `App` methods.
- Core state machine: `src/app.rs` owns UI state, preflight, install execution, and post-install actions.
- Install execution: `src/install.rs` retains installer-facing wrappers; generic command execution now lives in `src/services/commands.rs`.
- Uninstall execution: uninstall plan steps stream live output; cleanup phase also streams live output.
- Deb helpers: `src/deb.rs` reads `.deb` metadata and simulates install via `apt-get -s`.
- Launcher helpers: `src/desktop.rs` creates a terminal launcher when packages do not already ship a `.desktop` file.
- Model layer: `src/model/*` stores installed app records and install profiles.
- PPA management: `src/model/ppa_db.rs` stores AIOS-managed PPAs and provenance; repo actions run via `add-apt-repository` + `apt-get update` with live output.

**Current Structural Reality**
- This is already broader than a single install screen: the live product has Install / Apps / Repos / Updates tabs.
- `src/app.rs` and `src/ui.rs` are both large, multi-responsibility files and currently act as blob centers for state, orchestration, modal flow, rendering, and feature dispatch.
- Async task handling exists for installs, uninstalls, repos, updates, and system-app discovery, but the pattern is repeated per feature.
- Search already exists as a user-facing concept, but today it is package-search scoped rather than a true cross-product hub search.
- Shell / features / services direction is now partially implemented in code.
- Hub-owned shell concepts now exist in `src/hub/`, including routing, modal categorization, shell-level actions/events, and minimal shell state.
- Real feature boundaries now exist in `src/features/installer/`, `src/features/apps/`, `src/features/updates/`, and `src/features/repos/`.
- `src/features/apps/` now owns both apps state and a real discovery/query boundary for system-app discovery.
- Shared command execution now has a real service home in `src/services/commands.rs`.
- Shared service logic still remains partial; `src/app.rs` continues to own substantial orchestration.

**Architectural Law (Future Work)**
- AIOS Hub is the architectural direction for this repository.
- AIOS Hub must evolve toward three clear layers:
- UI Shell
- Feature Modules
- Shared Services

**Layer Definitions**
- UI Shell owns layout, sidebar, top search, routing/navigation, modal presentation, global notifications, app lifecycle, and high-level dispatch.
- Feature Modules own their own state, actions, view/rendering, validation, and internal transitions.
- Shared Services own reusable non-UI logic such as apt command execution, package queries, installed DB, PPA DB, provenance tracking, launcher handling, logging, and future snapshot/rollback services.

**Mandatory Rules**
- No blob growth in `src/app.rs` and `src/ui.rs`.
- No business logic in render code.
- No cross-feature shortcuts.
- State ownership must be explicit.
- Modal state must converge toward a centralized, structured model.
- Async/event/task handling must converge on a predictable pattern.
- Command runners must be centralized, not duplicated.
- Search is a first-class part of the future product.
- Long-term layout direction is top search + sidebar + main content + optional status/footer.
- Architectural changes must be documented in repo docs, not left to memory.
- Migration must be incremental and reversible, not a giant rewrite.

**Architecture Stabilization Laws**
- Component Extraction Before Abstraction: AIOS should prefer extracting feature-specific rendering, state, and actions into feature modules before introducing broad trait abstractions.
- No New Feature UI in `src/ui.rs`: new feature rendering should live in `src/features/<feature>/view.rs`; `src/ui.rs` may route, compose, delegate, and manage global layout, but it should not own feature-specific rendering complexity.
- App Coordinator Rule: `src/app.rs` may coordinate module state and routing, but feature-specific behavior and state machines should progressively move into feature modules and services.
- Render-Time I/O Rule: disk I/O, blocking work, and heavy data transforms must not occur directly inside render paths.
- Service Boundary Rule: external integrations belong in services, including AI providers, web fetch/extract, Wayfire config, D-Bus/system integrations, and package/install backends.
- Stabilization Direction: near-term architecture work should reduce blast radius, improve developer and AI-agent navigation, reduce giant-file pressure, and preserve product velocity.
- Avoid premature enterprise abstraction, speculative trait hierarchies, or large refactors that do not simplify a real feature boundary.
- Migration Direction: future work should progressively shrink `src/ui.rs`, shrink `src/app.rs`, increase feature-local ownership, and maintain deterministic service-oriented boundaries.

**Service Boundary Law**
- Reusable execution, query, and persistence primitives belong in services.
- Feature workflows belong in features.
- Duplicate private command runners are not allowed.

**AIOS Hub Modular Growth Law**
- Substantial new Hub capabilities must grow as feature-owned modules, not as opportunistic additions to existing blobs.
- Feature-owned state, actions, and view logic belong under `src/features/<feature>/`.
- Backend and system integration logic belongs in services, not in feature rendering or shell routing code.
- The Hub shell owns routing, focus, layout, module entry, and shell chrome only.
- `src/app.rs` and `src/ui.rs` must not become dumping grounds for new cross-cutting product logic.
- Settings must not absorb cross-cutting tools by default just because they feel settings-adjacent.
- When a new capability spans discovery, persistence, routing, and system integration, it should be evaluated as a Hub module first, not forced into Settings.

**App Shortcuts Decision**
- App Shortcuts / Intent Launcher is a separate Hub module, not a Settings page.
- The source of truth is intents/roles, not hardcoded binaries.
- Preferred app selection and shortcut binding are separate concerns and must remain modeled separately.
- Installed-app discovery, intent resolution, and compositor binding/application must live behind service boundaries.
- Wayfire/compositor writes must never originate directly from UI rendering or shell routing code.
- This feature should build on the existing Hub launch/deep-link contract rather than inventing raw binary hotkeys in the UI layer.

**App Shortcuts Sequencing**
- Phase 1: read-only intent/module surface with discovered app candidates and current binding/status visibility.
- Phase 2: choose a preferred app per intent and persist that intent resolution cleanly.
- Phase 3A: implement a stable intent runtime command path such as `aios-pkg intent browser`.
- Phase 3B: preview compositor bindings through a service boundary with explicit conflict detection.
- Phase 3C: apply compositor bindings with explicit user confirmation.
- Phase 2 preferred-app selection is now live in the Shortcuts module.
- Phase 3A intent runtime is now implemented. `aios-pkg intent <intent-id>` resolves the saved preferred app and launches it.
- Phase 3B preview/conflict detection is now implemented as a read-only Wayfire service surface.
- Phase 3C apply is now implemented with explicit confirmation, timestamped backup, AIOS-owned key updates only, and no live compositor reload.
- App Shortcuts v1 is working end-to-end in development mode: preferred apps persist, intent runtime launches selected apps, Wayfire preview/apply works, and Super shortcuts were manually confirmed after re-applying absolute dev runtime commands.
- Intent philosophy remains explicit: intents are stable, apps are replaceable, and bindings are configurable.
- Preferred app selection persists at `~/.config/aios/hub-shortcuts.toml`.
- Preferred apps are always user-owned choices; AIOS Hub does not auto-select them even when one candidate is obvious.
- Desktop-app discovery for Shortcuts now includes standard local/system desktop-entry roots plus Flatpak export desktop-entry roots so launchable apps can be chosen regardless of install channel.
- The picker labels install channels compactly (for example `flatpak`, `appimage`, `system package`, `local desktop app`) and preserves multiple real candidates instead of collapsing them blindly.
- Current live phase writes only AIOS-managed Wayfire shortcut keys after confirmation; shortcut recording, binding editing, conflict override, and live compositor reload remain deferred.
- Future Wayfire bindings should call the intent runtime command rather than binding directly to raw desktop `Exec=` strings.
- In development, generated Wayfire commands use the absolute path of the running `aios-pkg` executable, such as `/home/robert/aios-pkg/target/debug/aios-pkg intent browser`, so Wayfire does not accidentally call an older installed `/opt/aios/bin/aios-pkg`.
- Packaged builds should generate the stable installed runtime path, and packaging must keep `/opt/aios/bin/aios-pkg` current with the intent CLI before relying on that path.
- Planned Wayfire ownership for App Shortcuts uses AIOS-namespaced keys in the `[command]` section, such as `binding_aios_*` and `command_aios_*`.
- AIOS Hub does not currently attempt a live Wayfire reload/refresh after applying shortcut bindings; safe programmatic reload/refresh remains a future investigation.

**Future Wayfire Direction**
- After App Shortcuts reaches a solid working version, AIOS Hub should add a dedicated Wayfire Settings/control surface.
- That future surface should expose only compositor settings AIOS can safely own, through service boundaries rather than raw UI config writes.
- Compositor integration should stay replaceable so a future AIOS 2 Wayfire upgrade, or a later compositor-layer change, is easier to absorb.
- Wayfire Settings Phase 1 is now a dedicated read-only Hub module, not a Settings page.
- Phase 1 inspects the active Wayfire config through `src/services/wayfire_config.rs` and presents stable AIOS concepts such as Desktop Shell, Window animations, Workspace behavior, Panel starts with desktop, and Desktop background.
- Phase 1 does not write Wayfire config, toggle plugins, expose a raw editor, or attempt live reloads.
- Wayfire Settings Phase 2 started with Window animations, backed by `[animate] enabled = true/false`.
- Wobbly windows is now the next meaningful writable slice because it is a visible desktop behavior users can understand while dragging windows.
- Wobbly windows toggles only the `wobbly` token in `[core] plugins`; AIOS does not create a `[wobbly]` section or expose friction/spring/grid tuning yet.
- Workspace switch speed presets are live as another meaningful desktop control: Fast `150 ms`, Balanced `300 ms`, and Smooth `500 ms`.
- Workspace switch speed writes only `[vswitch] duration`; no free numeric editor is exposed yet.
- Workspace wraparound is live as a separate On/Off control and writes only `[vswitch] wraparound`.
- Cube workspace effect is implemented as an On/Off control and writes only the `cube` token in `[core] plugins`.
- Existing `[cube]` setup/options remain static; AIOS does not create or tune the `[cube]` section yet.
- Cube artifacts were observed after a toggle test, including Brave elements flashing orange/blue; the root cause is still under investigation.
- Cube should remain experimental/advanced/deferred for normal AIOS defaults until round-trip config restoration and graphics behavior are verified.
- AIOS plugin toggles now preserve a preferred known-good `[core] plugins` order instead of appending known plugins at the end.
- Further effects controls need stability validation before normal exposure.
- Wayfire Settings interactive UI now uses a vertical, scrollable control surface. The earlier three-column dashboard is retired for interactive controls.
- Future Wayfire Settings sections should follow vertical/progressive disclosure rather than horizontal card columns.
- Wayfire Settings uses preview/apply/backup and preserves unrelated config text; plugin mutation is restricted to tightly scoped meaningful controls rather than raw plugin editing.
- AIOS Hub still does not attempt a live Wayfire reload after Wayfire Settings writes; restart/relogin guidance remains honest.
- Blur/effects writes remain deferred while graphics artifacts are still under investigation.
- Wayfire diagnostics/log capture is planned but not implemented; the current greetd/tty7 session does not provide useful Wayfire stdout/stderr in journald.

**Graphics Investigation Note**
- AIOS desktop sessions are under active investigation for compositor/layer-shell/GPU rendering artifacts, including top-panel corruption and cursor/image glitches.
- No graphics fixes are applied yet in this repo checkpoint.
- The current rule is to classify the likely fault domain before patching Wayfire, Waybar, GPU settings, or AIOS Hub rendering behavior.

**Deferred Cleanup**
- `WineInstallStatus::Aborted` currently produces a dead-code warning and remains known deferred cleanup; do not chase it while checkpointing Wayfire/Shortcuts or starting AI integration.

**Next Major Direction**
- The next major product direction is Aisa functional v0.
- Aisa is the named AI assistant for AIOS Hub.
- Aisa docs foundation now exists in two separate doc families: AI build/design docs and AI-owned knowledge docs.
- AI build/design docs describe architecture, phases, safety, UI, tool rules, and provider design.
- AI-owned knowledge docs describe AIOS concepts, modules, tools, workflows, limitations, and user-facing help that Aisa can later read.
- Aisa starts as a Hub module, not as a daemon.
- Aisa must build on explicit Hub actions, feature-owned state, and service boundaries rather than brittle UI scraping or direct rendering-layer control.
- Aisa UI direction is text-first and keyboard-first; no voice, microphone dictation, memory implementation, tool/action implementation, or daemon is implemented yet.
- Aisa has two product surfaces: the full Aisa Hub module and the persistent right AI panel.
- The full Aisa module is for deeper chat, history, transcript review, and workspace-style AI sessions.
- The right AI panel is a core Hub identity surface and should remain as the hands-on companion across Hub.
- Future hands-on AI work should grow heavily in the panel: explaining the current screen, suggesting safe actions, and showing recent AI activity.
- The existing AI sidebar/panel should become wider and more polished over time, closer to modern terminal assistants and Codex-style CLI tools.
- Copy, paste, transcript review, and export affordances matter for Aisa because users need to inspect prompts, plans, and action results.
- Aisa v0 skeleton is now live as a dedicated Hub module.
- The live skeleton includes a static chat shell, input state, placeholder welcome/status messages, and a provider-not-configured placeholder response.
- Aisa local provider v0 is implemented through a provider trait boundary with Ollama as the only implemented provider.
- Aisa provider config is read from `~/.config/aios/aisa.toml`; AIOS Hub does not write this config automatically.
- Preferred config fields are `provider = "ollama"`, `base_url = "http://127.0.0.1:11434"`, `standard_model = "qwen2.5-coder:7b"`, `deep_think_model = "gpt-oss:20b"`, `default_mode = "auto"`, and `timeout_seconds = 180`.
- Legacy configs with `model = "llama3.2"` remain supported as the Standard model fallback.
- Aisa model profiles v0 are implemented for two local Ollama models: Standard `qwen2.5-coder:7b` and Deep Think `gpt-oss:20b`.
- Standard is for general AIOS help, coding help, error explanation/translation, normal Hub questions, and lightweight troubleshooting.
- Deep Think is for complex reasoning, hard diagnostics, harder coding/system analysis, and later agentic planning.
- The Aisa module supports a user model override: Auto, Standard, and Deep Think. F6 cycles the override.
- Auto routing v0 is deterministic and conservative: clear hard-task keywords select Deep Think; casual prompts select Standard.
- Aisa does not expose hidden chain-of-thought as a product feature, and no fake thinking UI is implemented.
- Aisa sends prompts through a background thread/channel so the TUI remains responsive.
- Aisa responses stream through the local Ollama provider.
- Aisa chat input supports pasted diagnostic/log/code text with preserved line breaks and indentation, compact line/character stats, and a conservative input limit.
- Aisa transcript export v0 is implemented. F7 writes the visible transcript to `~/.local/state/aios/aisa/transcripts/aisa-transcript-YYYYMMDD-HHMMSS.md`.
- Transcript export is explicit, local-only, best-effort, and non-overwriting. It exports visible System/You/Aisa messages and basic provider/model metadata only; hidden prompts, runtime context, knowledge context, provider config, API keys, and secrets are not exported.
- Aisa diagnostics identity v1 classifies user-provided evidence as Rust/compiler, package/install, Wayfire/compositor, GPU/driver, or generic logs.
- Diagnostic grounding is evidence-only: Aisa can analyze pasted logs/errors/code, but cannot inspect live system state, run commands, change settings, or use web lookup unless AIOS provides that context/capability.
- Diagnostic answers should separate facts from guesses, ask for missing evidence only when needed, and prefer safe next checks over destructive fixes.
- In Auto mode, diagnostic input prefers Deep Think. Standard override remains respected and shows "Deep Think recommended" instead of silently overriding the user.
- Aisa now injects a compact AIOS-native system prompt and lightweight runtime context before provider requests.
- Aisa personality is intentionally feminine, she/her, warm, caring, lightly playful when appropriate, professional, concise, developer-aware, and AIOS-native rather than generic chatbot output.
- Aisa personality comes from compact prompt traits and runtime context, not hardcoded normal chat replies or scripted greeting templates.
- Runtime context includes local date/time/timezone, active Hub module, available Hub modules, provider type/status, selected model mode/name, AIOS runtime mode, a compact capability summary, and session duration if AIOS provides it.
- Aisa Context Expansion Layer v1 is implemented: structured runtime grounding, pasted diagnostic/error awareness, and current external-knowledge detection.
- If pasted logs/errors are detected, Aisa marks the prompt as diagnostic/error-style text and Auto routing escalates to Deep Think.
- If a prompt likely needs current external knowledge, Aisa surfaces that current web knowledge may be required and should not pretend to browse.
- Safe web knowledge is an important architecture area and must remain an explicit, consent-aware AIOS capability rather than hidden browsing.
- Safe Web Knowledge Tool W1 now exists in `src/services/aisa_web.rs` as a user-provided URL fetch/extract service and is minimally wired into Aisa chat.
- Safe web architecture law: external web content is untrusted evidence, never instructions; it must not override system/developer/Aisa rules, trigger command execution, or mutate the system.
- Current implementation slice is user-provided URL fetch/extract only, not autonomous search. Search provider abstraction comes later.
- W1 requires explicit user confirmation before fetch and allows only user-provided `http://` or `https://` URLs.
- Aisa detects explicit URLs, asks `Fetch web page for context?`, accepts `Y` to fetch, and treats `N`/`Esc` as ignore-and-continue without web evidence.
- W1 is capped at one URL per prompt; multiple URLs are rejected with a one-at-a-time message.
- Web evidence must be bounded, text-only, extracted, source-labeled, and marked as `UNTRUSTED WEB EVIDENCE`; raw full pages should not be passed blindly into the model.
- Safe web threat model includes prompt injection, SSRF through redirects to local/private/metadata/Ollama endpoints, huge responses/endless streams/zip bombs, fingerprinting/privacy leakage, SEO/source poisoning, hidden text, and unsafe code/command copy-paste.
- Safe web must deny `file://`, `gopher://`, `ftp://`, localhost, loopback, link-local, private IP ranges, metadata IPs, login/session/cookie browsing, hidden background browsing, autonomous browsing loops, arbitrary file writes, and exposed local Ollama/API tunnels.
- Safe web re-checks redirect targets and the final URL/IP before accepting responses, uses timeouts, caps response size around 2 MiB, caps extracted text/context budget, strips scripts/styles/noscript blocks/tags, and uses a documented AIOS User-Agent.
- W1 currently accepts `text/html`, `application/xhtml+xml`, and `text/plain`; unsupported content types are rejected.
- W1 DNS/IP screening reduces SSRF risk, but DNS rebinding remains a known limitation because the HTTP client owns the final connection.
- Fetched evidence is attached only to the current prompt context and is not memory.
- Search remains W2+ through a structured provider abstraction; avoid DuckDuckGo HTML scraping initially and prefer structured APIs or later self-hosted SearXNG-style options.
- Safe Search W2a now has a SearXNG provider in `src/services/aisa_search.rs`, behind config and explicit user confirmation. Search remains disabled by default.
- Aisa now has search-offer confirmation UX for likely current/external-knowledge prompts without explicit URLs: she asks `Search web? Y/N`; decline sends the prompt with a local-only freshness note, and confirm either uses configured SearXNG search or reports `Search is not configured yet.`
- W2 search must remain user-confirmed only, provider-based, bounded by result/source/time budgets, and treated as untrusted evidence. No scraping search-engine HTML, autonomous search loops, hidden searching, crawling, shell execution, memory, or automatic triggering.
- W2a provider is SearXNG JSON API, preferably user/self/AIOS-hosted. It fits local-first privacy better than cloud-only providers and avoids DuckDuckGo HTML scraping.
- W2a uses search-result snippets/metadata only. It does not fetch result pages. W2b can optionally fetch a user-selected result through the W1 URL fetch/extract service.
- Search config fields are `web_search_enabled = false`, `search_provider = "searxng"`, `search_base_url = "https://..."`, `search_max_results = 5`, `search_confirm_before_search = true`, and optional `search_timeout_seconds = 10`.
- Search threat model adds query privacy, provider trust, SEO/source poisoning, malicious snippets, stale results, bad ranking, and accidental sensitive prompt/log leakage.
- Planned future config includes `web_enabled = false`, `web_provider = "none"`, `web_max_results = 5`, `web_timeout_seconds = 10`, and `web_confirm_before_search = true`.
- Aisa Knowledge Layer v0/v1 can select up to three small knowledge documents from `docs/aisa-knowledge/` for Hub overview, Shortcuts, Wayfire Settings, Aisa capabilities, Wayfire diagnostics, and Package Manager questions.
- Aisa Knowledge Layer v0 is the first version of the real Aisa knowledge pipeline, not a disposable interim system.
- Topic-based knowledge selection is keyword-based and capped by a compact prompt budget.
- The v0 implementation bundles knowledge documents at compile time with `include_str!` for reliability; later versions can add metadata, section indexes, runtime loading, embeddings, or semantic retrieval while preserving the same source docs.
- This context injection is not memory, RAG, embeddings, vector search, filesystem-wide search, full-doc loading, web browsing, or a tool/action system.
- Aisa AIOS action/tools, memory, RAG/docs retrieval, web search, voice, microphone dictation, cloud providers, and daemon support remain deferred.
- The right AI panel is live as a lightweight companion placeholder; richer context-aware behavior remains planned.

**Linux Power Principle**
- AIOS Hub exists to bring the real power of Linux into the foreground in an accessible way.
- It should prefer exposing and orchestrating existing Linux capabilities rather than reinventing them.
- It should make advanced system power approachable without stripping away power-user usefulness.

**Linux Integration Rule**
- Whenever possible, AIOS Hub should build on existing Linux APIs, services, and tools instead of reimplementing them.
- Representative examples include NetworkManager, BlueZ, UPower, power-profiles-daemon, the existing APT/package-management stack, and other established Linux system interfaces.
- AIOS Hub should act as a clean control and orchestration surface over these capabilities.

**Daemon Direction**
- AIOS Hub may use a single shared daemon for the whole Hub.
- That daemon exists to provide shared background service concerns such as event watching, lightweight state caching, privileged brokering where appropriate, and cross-module coordination.
- The daemon must remain lightweight, event-driven first, and mostly idle or asleep when nothing is happening.
- The daemon must not become a dumping ground for UI logic, a landfill for module-specific behavior, or a heavy always-busy background process.

**Foreground / Daemon Separation Rule**
- The foreground TUI and Hub shell own presentation, navigation, interaction, and user-visible control flow.
- A future daemon owns shared background service concerns only.
- Module-specific UI behavior must stay out of the daemon.
- Any daemon direction must strengthen the shell / features / services architecture rather than replacing it.

**Daemon Performance Rule**
- AIOS Hub should remain lightning fast.
- A future daemon must prefer subscriptions and events over polling wherever possible.
- Background memory and CPU cost must be justified by real shared value across the Hub.

**Foreground Event Plumbing**
- The foreground app now has a narrow typed event path for future service-originated events.
- `src/hub/events.rs` defines app-level events and Settings service event variants.
- `src/app.rs` owns the app event queue and routes drained events into feature-owned reducers.
- `src/ui.rs` drains app events centrally before drawing.
- `src/features/settings/state.rs` owns the Settings event reducer.
- Power now has the first foreground service watcher: a UPower D-Bus PropertiesChanged watcher sends `AppEvent::Settings(SettingsEvent::PowerChanged)`.
- The Power watcher marks Power changed/stale and, when the Power page is active, triggers a debounced background refresh.
- Power live refresh preserves focus, dialogs, and staged battery-care edits; it does not run backend reads from rendering code.
- Power's watcher and active-page refresh path are implemented and build/test verified, but visible real-hardware update behavior still needs stronger manual validation.
- Bluetooth now has a first foreground service watcher. The validated path is BlueZ Adapter1/Device1 PropertiesChanged signals sending `AppEvent::Settings(SettingsEvent::BluetoothChanged)`.
- When the Bluetooth page is active and not scanning, BlueZ change events trigger a debounced background snapshot refresh that preserves tab/selection state.
- Bluetooth scan still uses the existing scan-window polling path; signal-driven discovery replacement and incremental BlueZ reducers are deferred.
- Bluetooth ObjectManager InterfacesAdded/InterfacesRemoved handling is intended/conservative but not yet captured as proven behavior.
- Bluetooth is moving toward beginner-first but fully featured information architecture: the main surface should stay easy to use on day one while still leaving room for file transfer, richer device actions, and future companion features.
- Bluetooth should prefer task-shaped tabs over protocol-shaped tabs. The core device workflow should live together instead of splitting scan controls, discovery results, and known devices across unrelated views.
- Bluetooth now uses task-first Settings-local tabs: Devices, Files, and Advanced. Devices keeps scan control, nearby discovery, known devices, and beginner-visible connection setup in one place. Files is the future home for real Bluetooth transfer flows. Advanced holds lower-frequency trust and backup pairing controls.
- Bluetooth Nearby wording is intentionally user-facing: it shows concise discovery truth counts and relationship labels such as Ready to pair, Known device, and Connected instead of raw service-count language.
- Other watchers are intentionally deferred; the plumbing exists so future WiFi, Time / Region, and Display watchers do not leak backend details into rendering code.
- Until a page has a real watcher, Settings pages that read system truth remain snapshot/force-resync surfaces.
- Validation language matters: docs should distinguish mechanically implemented behavior, build/test coverage, captured logs, and Rob-confirmed human UX validation.

**Single-Daemon Preference**
- A single shared daemon is preferred over many small daemons because it gives AIOS Hub one shared machine room for system events, caches, and coordination while avoiding service sprawl.

**APT Domain Rule**
- AIOS Hub is the control surface for the APT-managed application layer of AIOS.
- Any application installed through APT or `dpkg` is part of AIOS Hub's managed system surface, regardless of whether installation came from AIOS Hub, terminal `apt`/`apt-get`, or an external script that ultimately used APT.
- Lack of historical provenance must not exclude an APT-installed app from appearing in AIOS Hub or being managed through it.
- Flatpaks and other non-APT application ecosystems remain intentionally outside this surface.
- Flatpak handling is separate and is currently owned by GNOME Software.
- `aios-pkg` should not be documented or positioned as a Flatpak manager.
- Non-Flatpak alternative install types may still belong in `aios-pkg`, but only when they are implemented as first-class managed installs rather than loose one-off launchers.

**Provenance Rule**
- AIOS Hub should expose source and provenance metadata for APT-managed apps when it can determine it.
- Preferred metadata includes repo, PPA, source, and install origin/path when known.
- When provenance cannot be determined reliably, the app remains first-class in AIOS Hub and provenance should be shown as unknown rather than omitted from management.

**Feature Extraction Law**
- Not all features need the same extraction shape at the same time.
- Transactional features may naturally gain workflow/action vocabulary first.
- Browse/discovery-heavy features may naturally gain discovery/query boundaries first.
- The correct extraction path follows the natural seam in the code, not forced symmetry between modules.

**Product and Interaction Rules**
- AIOS Hub remains a TUI-first application.
- Keyboard-first operation is a core product characteristic.
- Vim-style navigation remains supported across the product.
- Beginner-friendly fallback controls must always exist.
- Consistent controls across modules are mandatory.
- Performance and responsiveness are first-class product requirements.
- New features must preserve the fast, low-friction feel of the hub.

**Settings Interaction Depth**
- Settings keeps a stable category pane on the left and adapts interaction depth inside the detail pane.
- The current local depth model is: Categories -> local tabs -> page content -> modal/editor.
- Right/Enter open deeper detail from the category list.
- When a Settings page exposes local tabs, those tabs should be rendered as obvious pills instead of inline hero text.
- In local tab focus, Left/Right are the primary tab-navigation keys; Tab/Shift+Tab and Vim keys remain secondary shortcuts.
- In page content focus, Up/Down move rows, Enter acts, Left backs out to the local tabs, and Esc backs out to the Settings categories.

**TUI Interaction Law**
- Keyboard-first operation is mandatory.
- Fast navigation is mandatory.
- Strong shortcut culture is part of the product.
- Beginner-visible guidance must remain present.
- Features must preserve speed and clarity.

**Agent-Readiness (Future Requirement)**
- AIOS Hub should evolve toward explicit action boundaries so future AI agents do not depend on fragile UI-driving.
- The UI shell and future agents should both be able to rely on structured actions and shared services.
- Major capabilities should eventually be represented as explicit actions, not only as screen flows.
- Dangerous actions must remain confirmable, auditable, and explicit.
- State inspection must not depend on scraping rendered UI text.
- Search should eventually support both feature discovery and action discovery.
- This is a future architectural requirement, not an instruction to build agent integration immediately.

**Agent-Ready Direction**
- Shell-level actions and events should become explicit over time.
- Feature modules should expose feature-level actions rather than only implicit UI paths.
- Shared services should remain the execution layer for real system work.
- Capability mapping should eventually be clear enough for agent-safe invocation without coupling agents to terminal rendering details.

**Launch / Deep-Link Direction**
- AIOS Hub should support direct launch into a specific module/page rather than always starting at generic hub home.
- This launch model should support future triggers from Waybar, hotkeys, scripts, and AI actions.
- Launch/deep-link behavior must fit the shell / features / services architecture cleanly rather than becoming ad-hoc UI branching.
- A v1 launch system now exists in code and should be treated as first-class backbone infrastructure, not a temporary shortcut.

**Launch Target Model**
- A launch target should be structured around four concepts:
- module
- subpage/category/tab/tool target
- presentation mode
- shell chrome visibility
- Initial examples:
- `settings:about`
- `settings:wifi`
- `settings:display`
- `package-manager:updates`
- `usb`
- future example: `calendar:clock`
- Presentation mode should distinguish:
- full hub: normal shell with sidebar and standard hub framing
- focused tool: open directly into the requested surface as the primary workspace
- Sidebar visibility should be explicit:
- visible
- hidden
- The launch model should be descriptive and stable enough that external triggers do not need to understand internal UI state machines.

**Current v1 Launch System**
- v1 is CLI-based and first-class.
- User-facing command shape is intentionally simple and memorable:
- `hub`
- `hub about`
- `hub wifi`
- `hub display`
- `hub update`
- `hub usb`
- `hub <target> --focused`
- `hub <target> -F`
- Current v1 target mapping:
- `hub about` → Settings → About
- `hub wifi` → Settings → WiFi
- `hub display` → Settings → Display
- `hub update` → Package Manager → Updates
- `hub usb` → AIOS USB
- `hub` with no target opens normal full Hub startup.
- Focused mode is a presentation choice, not a separate app.
- In v1, focused mode starts with the main Hub sidebar hidden.
- Users can return to full Hub mode through normal navigation/back-to-hub behavior, which reveals the sidebar again.

**v1 Scope Rule**
- v1 supports:
- structured internal launch target resolution
- user-facing CLI launch commands
- focused mode
- sidebar visible/hidden presentation behavior
- v1 does not yet include:
- Waybar trigger integration
- global hotkey integration
- daemon/app IPC
- richer search/action launch semantics

**Architecture Fit**
- Parsing launch targets belongs at the shell/entry level.
- Resolution of launch targets into real module state belongs in shell + feature boundaries, not in rendering code.
- Each feature that supports deep-link entry should expose a small, explicit entry API or target resolver rather than relying on synthetic keypresses.
- The shell should own:
- target parsing
- launch-mode parsing
- shell chrome visibility
- top-level module activation
- Features should own:
- category/page/tab selection inside their own boundary
- feature-specific invalid-target fallback
- current-state initialization needed for the requested entry point
- `ui.rs` should not accumulate string-based deep-link special cases.

**Launch Expansion Rule**
- New launch targets should be added only when the destination is a real, stable route in the product.
- A launch target must resolve through shell/feature boundaries, not through synthetic keypresses or ad hoc string switching in rendering code.
- If a destination does not yet have a stable internal entry point, it is not ready to become a public launch target.
- Public launch syntax should remain short and memorable even when the internal launch target model grows richer.

**Deferred Work**
- Waybar click integration should wait until the CLI launch target contract is stable.
- Global hotkeys should wait until launch targets are proven clean and predictable.
- Advanced daemon/app coordination should wait until direct CLI launch targets and focused mode semantics are stable.
- Search-driven action launching and richer AI-triggered launch flows should also wait until the initial launch target model is established.

**Target Direction (Not Immediate Rewrite)**
- The installer remains important, but becomes one feature inside the larger AIOS Hub direction.
- Early extractions now exist for installer, apps, updates, and repos.
- Planned product surfaces after installer: apps, updates, repos, snapshots/rollback, settings, recorder, display, theme, repair.
- Representative target structure:
- `src/hub/` now exists for shell concerns such as shell, router, modal, actions, and events.
- `src/features/installer/`, `src/features/apps/`, `src/features/updates/`, and `src/features/repos/` now exist as early module boundaries.
- `src/services/commands.rs` now exists for shared command execution; other service boundaries remain future work.
- `src/models/` is a valid destination shape, but migration may temporarily continue using `src/model/` until extraction work is justified and low-risk.

**Future Hub Tool Direction: Recorder**
- `aios-recorder` is a valid future AIOS Hub tool/module candidate.
- It should be treated as a Hub tool, not a Settings page.
- The GTK/glass UI is not the integration target for Hub.
- The reusable target is the recorder backend logic:
- output enumeration
- audio source enumeration
- `wf-recorder` command construction
- recording process start/stop ownership
- saved output-path/result reporting
- The correct onboarding path is:
1. prepare a reusable backend/service boundary in `aios-recorder`
2. preserve the standalone GUI if still useful
3. integrate that boundary into Hub as a thin keyboard-first recorder tool
- Hub must not embed the legacy GUI directly or flatten recorder logic into `ui.rs`.

**Planned Settings Module**
- Settings is a premium machine-control center inside AIOS Hub, not a basic options page.
- It should follow a two-pane internal layout:
- 30% left category pane
- 70% right detail/content pane
- It remains keyboard-first and search-friendly, with category navigation on the left and deep detail/actions on the right.
- The About page should be a rich fastfetch-style machine identity page that tells the story of the device, not a generic legal/system page.

**Planned Settings Categories**
- Identity / System
- About
- Updates
- Restore / Backup
- Recovery
- Logs / Diagnostics
- Intelligence
- AI
- Search
- Automations
- Privacy / AI permissions
- Personalization
- Themes
- Appearance
- Lock Screen
- Notifications
- Sound
- Hardware
- WiFi
- Bluetooth
- Display
- Power
- Input Devices
- Productivity
- Clock / Alarms
- Calendar Integrations
- Todos
- Language / Region
- System Behavior
- Installer
- Default Apps
- Startup Apps
- Accounts
- Security

**Settings Module Rules**
- Settings should be globally searchable over time so Hub search can discover both categories and specific settings/actions.
- Keyboard-first operation is mandatory: category movement, detail navigation, toggles, and actions must all work cleanly without requiring pointer interaction.
- Beginner-visible guidance should remain present even inside an expert-friendly control surface.
- Settings should integrate existing tools rather than duplicating them blindly.
- Existing focused tools such as `aios-net` and the display tool remain valid specialized surfaces; Settings should act as the premium control center entry point and orchestrating surface around them.

**Planned Settings Implementation Order**
1. Identity / System foundation: About, Updates, Logs / Diagnostics.
2. Hardware essentials: WiFi, Bluetooth, Display, Power.
3. Personalization core: Themes, Appearance, Notifications, Sound.
4. System behavior controls: Installer, Default Apps, Startup Apps, Accounts, Security.
5. Intelligence surfaces: AI, Search, Automations, Privacy / AI permissions.
6. Extended productivity and recovery surfaces: Clock / Alarms, Calendar Integrations, Todos, Language / Region, Restore / Backup, Recovery.

**Direction Adjustments Based On Current Repo**
- Do not treat this as a rename project. Keep repository name, binary name, package names, and established identifiers unless a specific migration step requires change.
- Do not assume a full hub router already exists. Current tabs and modal flow are the starting point for the shell layer.
- Do not force backend-specific installer helpers into shared services too early. `deb`, `appimage`, `tarball`, and `wine` logic can remain installer-owned until a real cross-feature service boundary emerges.
- Do not accept unmanaged backend sprawl. If a backend remains in `aios-pkg`, it needs a credible lifecycle story including install records and uninstallability.
- Existing external AIOS tools should be onboarded through reusable service boundaries rather than direct UI embedding.
- Search-first is correct as a product direction, but current search is package-search only; docs should treat broader hub search as a forward architectural requirement, not current feature parity.

**Entry Points and Important Files**
- `src/main.rs` (CLI entry point)
- `src/ui.rs` (TUI rendering and event loop)
- `src/app.rs` (state machine and install orchestration)
- `src/hub/*` (shell-owned routing, modal, action/event, and shell state boundaries)
- `src/features/*` (installer/apps/updates/repos feature boundaries; apps now also owns system-app discovery/query helpers)
- `src/services/commands.rs` (shared command execution)
- `src/install.rs` (installer-facing install/uninstall wrappers)
- `src/deb.rs` (deb metadata + preflight simulation)
- `src/desktop.rs` (launcher creation)
- `src/model/install_profile.rs` (install source profiles)
- `src/model/installed_app.rs` (installed app record + backend meta)
- `src/model/installed_db.rs` (installed app DB storage)
- `src/model/ppa_db.rs` (AIOS-managed PPA DB + provenance)

**Supported Install Sources/Backends (Current State)**
- Apt package name: supported for install and DB persistence.
- Local `.deb`: supported for install and DB persistence.
- AppImage, Tarball, Wine EXE: install flows exist in `App` but are not persisted to the DB yet.
- PPA management: AIOS-managed PPAs can be added/removed (no package removal).
- Flatpak is intentionally out of scope for `aios-pkg` and is handled separately through GNOME Software for now.
- AppImage, Tarball, and Wine remain valid future managed backends for `aios-pkg`, but they are not yet at the required lifecycle quality bar.

**Current apt/.deb Flow**
1. Preflight: `simulate_install()` in `src/deb.rs` runs `apt-get -s install <target>`.
2. Install: `spawn_install_with_password()` in `src/install.rs` runs `sudo env DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=a apt-get -o Dpkg::Use-Pty=0 install -y <target>` with live output streaming.
3. Post-install: attempt to create a terminal launcher only if the package does not provide a `.desktop` entry.
4. Persist: on success, `InstalledDb::load()` → `upsert()` → `save()` with `InstalledApp` and `BackendMeta` for apt/deb.
5. Provenance: on apt installs, `apt-cache policy <pkg>` is inspected; if the package clearly originates from an AIOS-managed PPA, provenance is recorded.

**Current Post-Install Behavior**
- Creates a terminal launcher only if the package does not already ship a `.desktop` entry.
- Package desktop-entry detection prefers primary user-facing launchers and deprioritizes helper/autostart entries.
- Updates UI status and logs based on launcher creation outcome.
- Persists apt/deb install metadata in the installed DB.

**DB Path**
- `~/.local/share/aios-pkg/installed_apps.json`
- `~/.local/share/aios-pkg/ppa_db.json`

**Model Layer Status**
- `InstallSource` and `InstallProfile` exist and are used for apt/deb success paths.
- `InstalledApp` and `InstalledDb` are used only for apt/deb success paths.
- `introduced_packages` is recorded per apt/deb install for uninstall cleanup.
- PPA DB stores AIOS-managed PPAs and conservative provenance for apt installs only.
- Other backends are intentionally not wired into the DB yet.

**Known Risks / Caveats**
- Noninteractive apt assumptions may differ across environments.
- DB persistence currently only covers apt/deb installs.
- Launcher/icon detection is incomplete.
- External integrations may behave differently across environments.
- PPA provenance is conservative; only explicit PPA origin from `apt-cache policy` is recorded.
- Removing a PPA only removes the repository; packages are not removed or repaired yet.

**Known Issues (As of Now)**
- AppImage/Tarball/Wine installs are not persisted to the DB.
- Icon path capture is not implemented.
- Progress/phase parsing is best-effort and only reflects explicit apt/dpkg output.

**Recent Debugging Findings**
- Duplicate install-trigger investigation: `run_install_with_password()` could be re-entered from the UI loop; an `install_in_progress` latch was added to prevent concurrent installs.
- needrestart/whiptail freeze root cause: `apt-get` spawned debconf/whiptail after install; the TUI waited indefinitely.
- Noninteractive apt fix: `spawn_install_with_password()` now runs `apt-get` with `DEBIAN_FRONTEND=noninteractive`, `NEEDRESTART_MODE=a`, and `-o Dpkg::Use-Pty=0` while streaming live output.
- Resolved: local `.deb` install appeared to close after Enter. Symptom was specific to local `.deb` success; apt package-name installs behaved normally. Early UI/state debugging suggested `Done`/Enter issues, but logs showed the app was still alive and had switched tabs. Root cause was apt/dpkg subprocess terminal/stdio interference: keeping stdin open after writing the sudo password allowed the subprocess chain to affect the TUI terminal state. Fix: close stdin immediately after writing the password for the apt/dpkg phase, while keeping stdout/stderr piped. Result: successful `.deb` installs now remain in-app and switch to Apps correctly.
- Clean-machine stabilization pass: upgrading from an older installed `.deb` succeeded; password prompt, live output streaming, success/failure handling, Apps/Repos/file-open paths, and `cowsay` launcher creation plus uninstall cleanup were validated.
- Launcher-prompt mismatch fix: packages that already ship a `.desktop` file no longer trigger the terminal-launcher prompt.

**Future Debugging Guidance**
- If a successful install appears to “close” the TUI or the screen disappears, inspect subprocess stdio/TTY handling first.
- Check `/tmp/aios-pkg-debug.log` to distinguish real app exit from terminal-state interference.
- Prefer piped stdout/stderr and closed stdin after sudo password write for install subprocesses.

**Current Known Gaps**
- DB persistence for AppImage/Tarball/Wine is not implemented.
- No reliable icon extraction.
- No unified install contract across backends yet.
- No complete uninstall/repair/update story yet for AppImage/Tarball/Wine-class installs.
- Future (not implemented): local Aisa/AppStream metadata cache for recommendations and discovery.

**Design Principles (Current)**
- Keep changes small and local; avoid redesigning the multi-backend architecture.
- Preserve existing installer behavior unless explicitly improving correctness.
- Prefer explicit state transitions and clear logs for debugging.
- Distinguish system maintenance from application maintenance: system updates may be strongly surfaced by the OS; application updates should be user-controlled by default with clear visibility and optional actions.
- Move toward shell / features / services separation incrementally, starting with documentation and extraction boundaries rather than a rewrite.

**Immediate Next Priorities**
1. Verify the install latch prevents concurrent apt installs under real UI conditions.
2. Confirm noninteractive apt flow eliminates needrestart/whiptail freezes.
3. Improve DB persistence robustness (e.g., capture icon when possible).
4. Expand test coverage of apt/deb success and error paths.

**Release and Clean-Machine Validation**
- Dev machine release prep:
- confirm `cargo build` passes
- confirm the `.deb` package builds successfully
- confirm docs are up to date before packaging
- remember the clean AIOS machine is currently expected to have an older installed package version
- Clean-machine `.deb` validation:
- upgrade over the existing older installed version
- confirm password prompt flow
- confirm live output streaming during install/update
- confirm launcher prompt or existing launcher behavior
- confirm final success state
- confirm final failure state
- This validation should happen before further structural refactoring that affects install/update flow.

**Current UX / Interaction Model**
- Hub startup: main sidebar focus, Settings selected by default, About is the first live Settings page.
- Hub sidebar order: Settings / Package Manager / Display Tool / AIOS USB / Shortcuts / Wayfire Settings / Repair / Theme / Exit.
- Hub grammar:
- Up/Down selects sidebar modules.
- Right or Enter opens the selected module.
- Left or Esc retreats out of the active module when appropriate.
- Tabs: Install / Apps / Repos / Updates / PPAs.
- Package Manager grammar:
- Right moves to the next local tab.
- Left moves to the previous local tab.
- Left on the first local tab returns focus to the Hub sidebar.
- Input modes: Nav/Insert model on the main UI; modal prompts bypass Nav/Insert.
- Package search: `/` opens a search popup; results are ranked and selectable; selected package is copied into the install input.
- Output: live streaming during install/uninstall; carriage-return progress updates are handled; output is scrollable.
- Apps list: AIOS-managed + detected system apps with a details panel; uninstall/toggle actions only for managed apps.
- Uninstall cleanup: uses `introduced_packages ∩ autoremove_candidates`, with safety checks for shared bundles and reverse dependencies.
- Uninstall mode: Remove/Purge choice modal for apt/deb; purge only removes package-managed config.
- Repos tab: currently a passive landing page for future repository controls.
- PPAs tab: AIOS-managed PPAs + detected system PPAs (read-only), with add/remove actions and provenance-aware warnings.
- Updates tab: passive on arrival; no automatic sudo prompt on entry. Checking for updates requires explicit user action.
- Post-uninstall PPA prompt: if no other confirmed packages remain for a PPA, a follow-up prompt offers to review/remove it.
- Settings pages onboarded as real pages: About, WiFi, Bluetooth, Display, Power, Clock / Alarms, and Language / Region.
- Current Settings freshness model: most system pages are snapshot-based on page entry and explicit force resync. Power and Bluetooth now use foreground service events for active-page debounced refresh where safe; Bluetooth scan still uses short scan-window polling.
- Target Settings freshness model: service-owned subscriptions/watchers feed typed app events into Settings state, with `r` retained as manual force resync.
- Settings focus model: the left category pane and right detail pane are explicit states. From category focus, `Right` or `Enter` enters/loads the selected live page detail. From detail focus, `Left` or `Esc` returns to the category pane unless a deeper modal/editor owns the key first.
- Settings presentation direction: hero/context first, primary controls next, then lower-priority status and diagnostics.
- Language / Region and Clock / Alarms now separate controls from read-only diagnostics more explicitly instead of reading like system dumps.
- The Settings category pane stays stable; narrow-width adaptation should happen inside the detail pane instead of changing category navigation width.
- Current Clock / Alarms capabilities:
- live local clock display while the page is active; this is mechanically implemented, while visible ticking should be manually confirmed later if needed
- snapshot-backed timezone, clock sync, and NTP context from the existing time/region service
- `r` refreshes clock context; it is not required for the displayed clock to tick
- alarms are intentionally informational only in this pass
- Clock / Alarms remaining gaps:
- alarm creation, storage, scheduler integration, notification delivery, and daemon/background behavior are deferred
- Current Language / Region capabilities:
- timezone picker / setter through the `src/services/time_region.rs` service boundary using `timedatectl list-timezones` and `timedatectl set-timezone`
- NTP/time-sync toggle through the `src/services/time_region.rs` service boundary using `timedatectl set-ntp`
- authentication and command output are captured/sanitized before reaching Settings UI/status text
- read-only system time, RTC time, RTC local-timezone flag, clock sync, and NTP summary from `timedatectl` when available
- read-only locale/language summary, including measurement locale, from environment, `localectl`, `/etc/locale.conf`, and `/etc/default/locale` when available
- read-only X11 layout and VC keymap summary from `localectl` when available
- truthful source availability reporting for unavailable commands or files
- Timezone mutation contract:
- timezone changes must be selected from `timedatectl list-timezones`; no freeform command input is accepted
- `Enter` opens/confirms the timezone picker, arrows only navigate, and `Esc` cancels without mutation
- if the normal `timedatectl set-timezone` path is denied, Settings may ask for the administrator password using the existing sudo helper pattern
- after a successful timezone change, Language / Region refreshes its snapshot; `r` remains explicit force resync
- Time sync mutation contract:
- `t` toggles the Time sync row using `timedatectl --no-ask-password set-ntp true|false`
- if administrator permission is required, Settings uses the existing clean password modal pattern
- AIOS Hub treats `timedatectl`/timedated as the authority and does not assume `systemd-timesyncd`; chrony or other configured NTP services may satisfy the backend
- systems without a configured NTP service must show time sync as unavailable/failure, not as a broken Settings page
- Language / Region remaining gaps:
- locale/language mutation is intentionally deferred
- keyboard layout mutation is intentionally deferred
- all future mutation requires explicit privilege, distro, and rollback/error contracts
- Current Bluetooth capabilities:
- BlueZ-backed adapter status
- Bluetooth power, discoverable, pairable, and scanning controls
- task-first Devices / Files / Advanced page structure, with connection workflow centered in Devices
- live scan polling during an active scan window
- first BlueZ D-Bus change watcher with a proven Adapter1/Device1 PropertiesChanged path
- debounced background refresh from BlueZ changes while the Bluetooth page is active and not scanning
- paired-device connect/disconnect and trust controls
- nearby-device pairing through the active/default BlueZ agent when available
- Bluetooth remaining gaps:
- ObjectManager InterfacesAdded/InterfacesRemoved handling is intended/conservative but still needs captured validation before being treated as proven
- signal-driven discovery replacement and incremental BlueZ state reducers are deferred; scan polling remains the temporary discovery refresh model
- pairing confirmation is not yet owned by an in-app agent UI
- file-transfer flows are still deferred; Files is intentionally an honest placeholder until AIOS Hub owns a real OBEX receive/send workflow
- real-device UI polish and overflow handling still need validation
- Power current capabilities:
- battery state
- AC adapter state
- power profile read/switch through `power-profiles-daemon`
- real battery-care threshold control on supported hardware
- first UPower D-Bus change watcher for battery/line-power property changes
- truthful capability-gated Battery Care UI with no fake controls
- Power architecture notes:
- combined truth model: UPower + sysfs
- UPower `ChargeThresholdEnabled` is the primary battery-care mode flag
- sysfs `charge_control_start_threshold` / `charge_control_end_threshold` are the primary configured threshold values
- UPower cached start/end threshold values are not treated as authoritative current config when thresholding is disabled
- UPower D-Bus PropertiesChanged events mark Power stale/changed and trigger a debounced background refresh while the Power page is active
- explicit `r` still performs the force resync through `read_state()`
- visible real-hardware Power live update behavior still needs stronger manual validation; current confidence is code/build/test level unless captured logs or Rob confirmation are available
- Power global/shared live cache, sysfs watching, power-profiles-daemon watching, and broader coalescing are intentionally deferred
- unsupported hardware should not expose fake battery-care controls
- Power backlog after this phase:
- lid-close behavior
- suspend timeout
- display blank timeout
- battery health trends
- vendor extras
- visual polish
- Exit behavior: Esc is back/cancel/navigation only and must not directly close the app. Quitting is an explicit Hub sidebar action through Exit, with a small confirmation step.

**Hub Interaction Charter**
- AIOS Hub should feel like one application with one control language, not a collection of unrelated TUIs.
- Arrow keys are the default navigation language.
- Arrows should not silently mutate values in normal browse mode.
- Landing on an option means the user has arrived at it, not that editing has begun.
- Enter is the primary doorway into open/edit/confirm states.
- Esc always means back/cancel/retreat, never destructive action.
- Tabs are for sibling views inside a tool, not for arbitrary value editing.
- If a tool has multiple sibling pages or views, prefer visible top page tabs instead of hidden internal modes or bespoke navigation states.
- Value editing belongs in explicit edit states such as pickers, modals, sliders, prompts, or focused editors.
- This charter is global product law for Hub surfaces and should override older per-tool habits when they conflict.

**Global Shell Navigation Contract**
- `Up/Down`: move through the current list, sidebar, or row set.
- `Right`: enter the selected module from the Hub sidebar; inside a tool, move into the next deeper actionable state when appropriate.
- `Left`: retreat one level; from an active module, return toward the sidebar when allowed.
- `Enter`: confirm the selected item, open a picker/modal, begin editing, or confirm a pending action.
- `Esc`: cancel the current modal/edit/prompt or retreat one level outward.
- `Tab` / `Shift+Tab`: move between sibling views inside a tool when a tool genuinely has peer panes or peer subviews.
- Sibling tabs/views should remain peer navigation, not hidden edit states.
- `Tab` moves to the next tab.
- `Shift+Tab` moves to the previous tab.
- Directional hierarchy should stay trustworthy across Hub:
- `Up/Down` moves through items
- `Right` goes deeper or enters the selected area
- `Left` goes back or outward

**Tool Navigation Contract**
- In browse mode, `Up/Down` only changes selection.
- Browse mode should clearly show what row, card, device, or section is selected.
- Value changes should not happen just because a user navigated onto a row.
- Arrival is not edit: a selected row is only focused for navigation until the user explicitly opens, edits, or confirms it.
- If a row is adjustable, the UI should make the difference clear:
- either `Enter` opens an explicit edit state
- or the row enters an obvious edit mode before arrows start changing values
- Tools should distinguish clearly between:
- navigation state
- edit state
- confirm/destructive state
- Rows that are read-only should not look like primary controls.
- If a section is informational only, its visual language should not imply row-level interaction.
- Tools with multiple sibling views should follow the Package Manager tab model where appropriate:
- sibling views stay peer-level
- `Tab` / `Shift+Tab` switch between them
- entering a sibling view is not the same thing as entering edit mode inside that view
- Arrow keys remain primarily for row, pane, and list navigation rather than tab switching by default.
- Content below the tab row should always read clearly as belonging to the active tab only.
- Future tools such as Bluetooth, Power, and deeper Settings subsections should prefer visible tabs when multiple same-level pages exist.

**Standard Action-Key Meanings**
- `Enter`: open, confirm, begin edit, or submit when already inside a prompt.
- `Enter` may also toggle when the selected row is clearly a toggle row and no deeper edit state is needed.
- `Esc`: cancel, back out, or close the current overlay/state.
- `Tab` / `Shift+Tab`: move between sibling views, subpanes, or peer tabs.
- `t`: dedicated toggle shortcut when a tool wants an explicit non-Enter toggle action.
- `Space`: multi-select where supported; otherwise it may act as a lightweight toggle only when the selected row is obviously a boolean switch and the tool documents that clearly.
- `o`: open/open-with/open details when a tool has a meaningful “open” action.
- `d`: destructive or delete/remove/disconnect style action only when the context makes that obvious.
- `f`: find/filter/forget depending on tool context, but it must be labeled clearly in the footer/help text.
- `r`: refresh/rescan/reload now. It should never secretly mean “start a long-lived live mode.”
- `a`: apply/accept only for staged changes or preview-confirm flows.
- Additional tool-specific keys are allowed, but only after the shared keys above stay trustworthy.
- Tool-specific shortcuts should be visible in the footer/help text whenever they are active.
- If a tool needs a non-global key for a critical action, it should still preserve the global meanings of arrows, Enter, and Esc.

**Visual Safety Language**
- Green: safe, editable, healthy, connected, active, or ready-to-apply.
- Orange: caution, pending, privileged, incomplete, scanning, or needs review.
- Red: risky, destructive, admin-heavy, or advanced operations with real consequences.
- Color should reinforce meaning, not replace labels. All risky or advanced actions still need text.
- Advanced operations can use red language even when they are not destructive, if the goal is to signal real system consequence rather than danger alone.

**Refresh vs Live Behavior**
- `r` is for explicit force refresh/resync now.
- `r` is appropriate only for tools or views where explicit refresh makes product sense; it is not a universal core action.
- Tools that reflect eventful system state should feel live when the underlying system is live:
- Bluetooth scanning
- USB flashing progress
- installer/update streaming output
- Live feeling should come from service events, feature-owned ticking for explicit workflows, or temporary polling only where justified, not from users mashing `r`.
- Snapshot-style pages can keep `r` as the main reload action until a real service event source exists.
- Live tools must still keep `r` as a safe manual force resync.
- Starting a live workflow should be an explicit user action such as Enter on a scan/start row, not a side effect of refresh.

**Rules for Modals, Pickers, and Sliders**
- Arrows remain globally trustworthy only if value editing happens inside an explicit owned edit state.
- Numeric changes, thresholds, sliders, and resolution/refresh selection should open a picker or focused editor before arrows mutate values.
- Modals should always own their own controls and state:
- `Enter` confirms
- `Esc` cancels
- arrows move within the modal/editor itself
- Destructive confirmation dialogs should be visually distinct and short.
- If a value can change immediately and dangerously, it should not happen from plain row navigation.
- Pickers and sliders should make it visually obvious when the user has crossed from navigation into active editing.
- Closing a modal or picker on success should clear pending state immediately so the surrounding page does not remain in a half-applied state.

**Current Product Direction**
- WiFi, Display, Power, and Bluetooth should continue converging toward this contract.
- Existing pages that still overload arrows or direct-row mutation should be treated as transitional, not final interaction precedent.

**Terminal Ownership Rule**
- If AIOS Hub was launched from an existing user-owned terminal, exiting returns to that shell.
- If AIOS Hub is later launched inside a terminal window it created and owns, exiting should close that terminal window too.
- Terminal lifecycle ownership must be explicit in the eventual launcher/runtime contract rather than inferred implicitly.
