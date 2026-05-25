# AIOS-PKG Roadmap

**Direction**
- Product direction for this repo is AIOS Hub.
- This does not imply immediate renaming of the repo, binary, package names, file paths, or technical identifiers.
- Near-term work should treat the current installer as `features/installer` inside a broader hub architecture.

**Architecture Track**
- Establish and preserve three layers for future changes:
- UI Shell
- Feature Modules
- Shared Services
- Enforce these rules in incremental work:
- no blob growth in `src/app.rs` and `src/ui.rs`
- no business logic in render code
- no cross-feature shortcuts
- explicit state ownership
- centralized, structured modal state
- predictable async/event/task pattern
- centralized command runners
- search as a first-class product capability
- changes documented in repo docs
- migration incremental and reversible, never a giant rewrite
- shell / feature / service boundaries already exist in the repo and should be extended incrementally, not restarted from scratch

**Architecture Stabilization Laws**
- Component Extraction Before Abstraction: extract feature-specific rendering, state, and actions into feature modules before adding broad trait abstractions.
- No New Feature UI in `src/ui.rs`: new feature rendering belongs in `src/features/<feature>/view.rs`; `src/ui.rs` may route, compose, delegate, and manage global layout.
- `src/ui.rs` should not become the owner of feature-specific rendering complexity.
- App Coordinator Rule: `src/app.rs` may coordinate module state and routing, but feature-specific behavior and state machines should progressively move into feature modules/services.
- Render-Time I/O Rule: disk I/O, blocking work, and heavy data transforms should not happen directly inside render paths.
- Service Boundary Rule: external integrations stay isolated in services: AI providers, web fetch/extract, Wayfire config, D-Bus/system integrations, and package/install backends.
- Stabilization priority is reducing blast radius, improving developer and AI-agent navigation, reducing giant-file pressure, and preserving product velocity.
- Stabilization is not a license for premature enterprise abstraction or speculative trait hierarchies.
- Migration direction: shrink `src/ui.rs`, shrink `src/app.rs`, increase feature-local ownership, and keep deterministic service-oriented boundaries.

**Product Constraints**
- AIOS Hub remains TUI-first.
- Keyboard-first operation is a core product characteristic.
- Vim-style navigation remains supported across the product.
- Beginner-friendly fallback controls must always exist.
- Consistent controls across modules are mandatory.
- Performance and responsiveness are first-class requirements.
- New features must preserve the fast, low-friction feel of the hub.
- Fast navigation is mandatory.
- Strong shortcut culture is part of the product.
- Features must preserve speed and clarity.
- Settings should keep a stable category pane and push extra depth into the detail pane instead of hiding the left navigation.
- The current Settings-local depth target is: Categories -> local tabs -> page content -> modal/editor.
- When a Settings page has sibling views, render them as obvious local tabs with Left/Right as the primary tab-switch keys and Tab/Shift+Tab as secondary shortcuts.

**Agent-Readiness Constraint**
- Future architecture should support AI agent integration through explicit actions and shared services, not brittle UI-driving.
- Major capabilities should move toward shell-level actions/events, feature-level actions, and service-layer execution boundaries.
- Dangerous operations must remain explicit, confirmable, and auditable.
- State inspection should not require scraping rendered UI text.
- Search should eventually cover both feature discovery and action discovery.
- This is directional architecture guidance only, not an instruction to implement agent features now.

**Target Structure Direction (Not Immediate Rewrite)**
- `src/hub/` for shell, router, modal, search, actions, events
- `src/features/installer/`, `src/features/apps/`, `src/features/updates/`, and `src/features/repos/` now exist as early boundaries
- `src/services/` for apt, commands, launcher, DBs, logging, provenance, later snapshot/rollback
- `src/services/commands.rs` now exists for shared command execution; other service boundaries remain future work
- `src/models/` is a valid target shape, but existing `src/model/` may remain during migration
- Existing backend helpers (`deb`, `appimage`, `tarball`, `wine`) should stay installer-owned until a shared abstraction is actually justified

**Service Boundary Law**
- Reusable execution, query, and persistence primitives belong in services.
- Feature workflows belong in features.
- Duplicate private command runners are not allowed.

**AIOS Hub Modular Growth Law**
- Substantial new Hub features should land as feature-owned modules rather than as ad hoc growth in existing blobs.
- Feature-owned state/actions/view belong under `src/features/<feature>/`.
- Shared backend/system logic belongs in services.
- The Hub shell owns routing, focus, layout, and shell chrome only.
- `src/app.rs` and `src/ui.rs` must not become dumping grounds for new cross-cutting product logic.
- Settings should not absorb cross-cutting tools by default; tools that span discovery, persistence, routing, and system integration should be evaluated as Hub modules first.

**App Shortcuts / Intent Launcher Decision**
- App Shortcuts / Intent Launcher will be a separate Hub module.
- It is not a Settings page.
- The source of truth is intents/roles, not hardcoded binaries.
- Preferred app selection and shortcut binding must remain separate modeled concerns.
- Installed-app discovery, intent resolution, and Wayfire/compositor application belong behind service boundaries.
- Compositor config writes must not originate from UI rendering code.

**App Shortcuts Sequencing**
- Phase 1: read-only intent/module surface.
- Phase 2: choose preferred app per intent.
- Phase 3A: add a stable intent runtime / CLI launch path.
- Phase 3B: preview compositor bindings with explicit conflict detection.
- Phase 3C: apply compositor bindings once preview and ownership rules are trustworthy.
- Phase 2 is now the live implementation target: built-in intents, default shortcut labels, discovered candidate availability, searchable preferred-app selection, and persisted intent resolution.
- Phase 3A is now live: `aios-pkg intent <intent-id>` resolves saved desktop targets and launches them through the runtime service.
- Phase 3B is now live in read-only form: Wayfire shortcut preview/conflict detection exists, but config writes and apply actions are still deferred.
- Phase 3C is now live: Shortcuts can apply AIOS-managed Wayfire keys after confirmation, with timestamped backup and no live compositor reload.
- App Shortcuts v1 is now working end-to-end in development mode: preferred app selection persists, intent runtime works, Wayfire preview/apply works, and Super shortcuts were manually confirmed after re-applying absolute dev runtime commands.
- Intent philosophy remains explicit: intents are stable, apps are replaceable, and bindings are configurable.
- Preferred app choices persist at `~/.config/aios/hub-shortcuts.toml`, separately from any future compositor binding config.
- Preferred apps are never auto-selected for the user, even when candidate ranking is confident.
- Shortcuts discovery now includes Flatpak export desktop-entry roots in addition to the existing local/system desktop roots, but this remains app discovery for intent selection rather than Flatpak management.
- Picker rows now include compact install-channel identity labels so multiple real candidates such as Flatpak/AppImage/system variants remain visible and understandable.
- Future Wayfire bindings should call the intent runtime command rather than binding raw desktop `Exec=` strings directly.
- Development builds now generate absolute runtime command paths, for example `/home/robert/aios-pkg/target/debug/aios-pkg intent browser`, to avoid Wayfire resolving an older installed `aios-pkg`.
- Packaged builds should later generate the stable installed binary path, and packaging must keep `/opt/aios/bin/aios-pkg` current with the intent CLI.
- Planned Wayfire ownership for shortcut bindings uses AIOS-namespaced `[command]` keys such as `binding_aios_*` and `command_aios_*`.
- Only AIOS-owned compositor shortcut keys are writable now. Shortcut recording, binding editing, conflict override, and live compositor reload remain deferred until later phases.
- Future work should investigate a safe programmatic Wayfire reload/refresh path; AIOS Hub does not attempt live reloads today.

**Future Wayfire Settings Direction**
- After App Shortcuts reaches a good working version, AIOS Hub should add a dedicated Wayfire Settings/control surface.
- It should expose only Wayfire settings AIOS can safely own, through compositor services rather than raw UI config writes.
- Those compositor service seams should stay clean enough to support a future Wayfire upgrade or a larger compositor-layer change without rewriting the Hub surface.
- Wayfire Settings Phase 1 is now live as a dedicated read-only Hub module.
- Phase 1 uses a service-owned config snapshot and presents stable AIOS-level concepts above Wayfire details.
- No writes, plugin toggles, raw editor, or live reload are implemented in Phase 1.
- Wayfire Settings Phase 2 started with Window animations, backed by `[animate] enabled = true/false`.
- Wobbly windows is now the next meaningful writable slice because it visibly changes desktop behavior while dragging windows.
- Wobbly windows toggles only the `wobbly` token in `[core] plugins`; tuning keys such as friction, spring, and grid resolution remain deferred.
- Workspace switch speed presets are live: Fast `150 ms`, Balanced `300 ms`, and Smooth `500 ms`.
- Workspace switch speed writes only `[vswitch] duration`; no free numeric editor is exposed yet.
- Workspace wraparound is live as a separate On/Off control and writes only `[vswitch] wraparound`.
- Cube workspace effect is implemented as an On/Off control and writes only the `cube` token in `[core] plugins`.
- Existing `[cube]` setup/options remain static; AIOS does not create or tune the `[cube]` section yet.
- Cube artifacts were observed after a toggle test, including Brave elements flashing orange/blue; the root cause is still under investigation.
- Cube should remain experimental/advanced/deferred for normal AIOS defaults until round-trip config restoration and graphics behavior are verified.
- AIOS plugin toggles now preserve a preferred known-good `[core] plugins` order instead of appending known plugins at the end.
- Further effects controls need stability validation before normal exposure.
- Wayfire Settings interactive UI now uses a vertical, scrollable control surface. The earlier three-column dashboard is retired for interactive controls.
- Future Wayfire Settings sections should use vertical/progressive disclosure instead of horizontal card columns.
- Phase 2 uses preview/apply/backup, preserves unrelated config text, and exposes meaningful controls rather than raw config trivia or broad plugin editing.
- AIOS Hub still does not attempt live Wayfire reloads after Wayfire Settings writes; safe reload/refresh remains future work.
- Blur/effects controls stay deferred while graphics artifacts are under investigation.
- Wayfire diagnostics/log capture is planned but not implemented; current greetd/tty sessions may route Wayfire stdout/stderr to the tty instead of journald.

**Graphics Investigation Note**
- Active investigation is underway into compositor/layer-shell/GPU rendering artifacts in AIOS desktop sessions.
- No graphics fixes are applied yet; the current goal is fault classification before any Wayfire, Waybar, GPU, or Hub-rendering patches.

**Deferred Cleanup**
- `WineInstallStatus::Aborted` currently produces a dead-code warning and remains known deferred cleanup; do not chase it while checkpointing Wayfire/Shortcuts or starting AI integration.

**Next Major Direction**
- The next major product direction is Aisa functional v0.
- Aisa is the named AI assistant for AIOS Hub.
- Aisa docs foundation now exists in two separate doc families: AI build/design docs and AI-owned knowledge docs.
- AI build/design docs describe architecture, phases, safety, UI, tool rules, and provider design.
- AI-owned knowledge docs describe AIOS concepts, modules, tools, workflows, limitations, and user-facing help that Aisa can later read.
- Aisa starts as a Hub module, not as a daemon.
- Aisa should use explicit actions, feature-owned state, and service-layer execution boundaries rather than fragile UI-driving.
- Aisa UI direction is text-first and keyboard-first; no voice, microphone dictation, memory implementation, tool/action implementation, or daemon exists yet.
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
- File attachments, persistent chat database/history, and full multiline editing controls remain deferred.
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
- AIOS Hub should bring the real power of Linux into the foreground in an accessible way.
- Prefer exposing and orchestrating established Linux capabilities instead of reinventing them.
- Make advanced system power approachable without stripping away power-user usefulness.

**Linux Integration Rule**
- Whenever possible, build on existing Linux APIs, services, and tools such as NetworkManager, BlueZ, UPower, power-profiles-daemon, the existing APT/package infrastructure, and other established Linux system interfaces.
- AIOS Hub should act as the clean control and orchestration surface over those capabilities.

**Shared Daemon Direction**
- A future AIOS Hub may use one shared daemon for the whole Hub rather than many small daemons.
- That daemon should provide event watching, lightweight state caching, privileged brokering where appropriate, and cross-module coordination.
- Keep it lightweight, event-driven first, and mostly idle when nothing is happening.
- Do not let it become a dumping ground for UI logic, module-specific behavior, or heavy always-busy background work.

**Foreground / Daemon Separation Rule**
- The foreground TUI and Hub shell own presentation, navigation, and interaction.
- The daemon owns shared background service concerns only.
- Module-specific UI behavior must stay out of the daemon.

**Performance Rule**
- AIOS Hub should remain lightning fast.
- Prefer subscriptions and event-driven updates over polling wherever possible.
- Background CPU and memory cost must be justified by real shared value.

**Current Foreground Event Plumbing**
- A narrow typed app event path now exists for future service-originated updates.
- `src/hub/events.rs` defines `AppEvent` and `SettingsEvent`.
- `src/app.rs` owns the app event queue and routes events into feature reducers.
- `src/ui.rs` drains app events centrally before draw.
- `src/features/settings/state.rs` owns the Settings event reducer.
- Power now has a first UPower D-Bus PropertiesChanged watcher that sends `SettingsEvent::PowerChanged`.
- While the Power page is active, those events trigger a debounced background refresh that preserves focus and edit state.
- Power's watcher and active-page refresh path are implemented; visible real-hardware update behavior still needs stronger manual validation.
- Bluetooth now has a first BlueZ watcher. The proven path is Adapter1/Device1 PropertiesChanged sending `SettingsEvent::BluetoothChanged`.
- While the Bluetooth page is active and not scanning, those events trigger a debounced background refresh that preserves tab and selection state.
- Bluetooth scan still uses existing scan-window polling; incremental BlueZ reducers and signal-driven discovery replacement are deferred.
- Bluetooth ObjectManager InterfacesAdded/InterfacesRemoved handling is intended/conservative but not yet captured as proven behavior.
- Bluetooth is moving toward a beginner-first but fully featured shape. The first surface should stay easy to understand, while room remains for file transfer, richer device actions, and future companion-style features.
- Bluetooth should use task-shaped tabs rather than protocol-shaped tabs. Scan controls, nearby discovery, and known devices should stay together in the same everyday workflow.
- Bluetooth now uses task-first local tabs: Devices, Files, and Advanced. Devices keeps scan control, nearby discovery, known devices, and simple setup together. Files is the future home for real transfer flows. Advanced keeps lower-frequency trust and backup pairing controls available without dominating the main workflow.
- Nearby presentation should stay human-readable: short discovery truth counts are fine, but low-level service-count wording should stay out of the normal Settings surface.
- No NetworkManager, timedated/localed, power-profiles-daemon, sysfs, or display watchers are implemented yet.
- Settings system pages remain snapshot/force-resync surfaces until a real service watcher is added.
- Validation notes should separate mechanically implemented behavior, build/test verification, captured logs, and Rob-confirmed human UX validation.

**APT Domain Rule**
- AIOS Hub owns the APT-managed application layer of AIOS.
- APT or `dpkg` installed applications are first-class in AIOS Hub even when they were installed outside AIOS Hub itself.
- Flatpaks and other non-APT application ecosystems are intentionally out of scope for AIOS Hub.
- Flatpak handling is currently separate and owned by GNOME Software.
- `aios-pkg` should not expand into Flatpak management under the current product direction.
- Other non-Flatpak install types such as AppImage, tarball, and Wine remain valid future `aios-pkg` territory if they can be made first-class managed installs.
- First-class managed installs require organized lifecycle ownership: records, uninstall path, and clear metadata/provenance where possible.
- Provenance should be surfaced when known and shown as unknown when not determinable; lack of historical provenance must not exclude an APT app from Hub management.

**Feature Extraction Rule**
- Extend each feature along its strongest current seam instead of forcing structural symmetry.
- Transactional features may gain workflow/action vocabulary first.
- Browse/discovery-heavy features may gain discovery/query boundaries first.
- `src/features/apps/` now follows this pattern with state plus discovery/query ownership.

**Phase 0: Hub Refactoring Rules**
- Treat Install / Apps / Repos / Updates as proof that this repo is already broader than a single installer flow.
- Start by extracting boundaries, not by rewriting behavior.
- Initial shell and feature-state extractions now exist; continue from the current structure instead of replanning from zero.
- Continue feature extraction according to the actual code seam: workflows where lifecycle pressure is strongest, discovery/query where browse pressure is strongest.
- Keep search expansion on the roadmap, but do not pretend current package search is already hub-wide search.
- Add a first launch/deep-link contract before wiring external triggers such as Waybar buttons or hotkeys.

**Phase 1: Stabilization (apt/.deb)**
- Validate both CLI and external invocation paths (e.g., Yazi caller behavior).
- Confirm no interactive subprocesses appear (needrestart, debconf, whiptail).
- Ensure install always reaches `UiMode::Done` on success and error paths.
- Verify `install_in_progress` latch prevents concurrent installs.
- Treat install subprocess stdio/TTY handling as a stability-critical concern; do not let package backends inherit terminal control.
- Maintain live streaming output during install/uninstall; handle carriage-return progress updates.
- Keep output scrollable and redraw-safe (no stale characters).
- Keep uninstall mode choice (remove/purge) accurate and minimal.

**Release Prep Checklist (.deb Path)**
- On the dev machine, confirm `cargo build` passes.
- Confirm the release `.deb` package builds successfully.
- Confirm architecture/docs are up to date before packaging.
- Treat the clean AIOS machine as an upgrade target: it is expected to already have an older installed `.deb`.

**Clean-Machine Validation Checklist (.deb Upgrade Path)**
- Install the newly built `.deb` over the older installed version on the clean AIOS machine.
- Confirm the password prompt appears and accepts the expected sudo flow.
- Confirm live output streams during the upgrade and the TUI remains responsive.
- Confirm post-install behavior is correct: either launcher prompt appears, or existing launcher detection is reported cleanly.
- Confirm final success behavior reaches the expected success state and remains in-app.
- Confirm a failure case still reaches the expected failure state with visible output.
- Run this validation before further structural refactoring that touches install or update flow.

**Stabilization Checkpoint (Passed)**
- Clean-machine `.deb` upgrade from an older installed version was validated successfully.
- Password prompt flow, live output streaming, success path, failure path, Apps tab, Repos/PPA loading, and file-open path were validated.
- AIOS-created terminal launcher creation and uninstall cleanup were validated with `cowsay`.
- The launcher-prompt mismatch for packages that already ship a `.desktop` file was fixed after validation.
- Future work should continue from this validated base.

**Phase 2: Metadata + DB Reliability**
- Capture existing `.desktop` path when a package already provides one.
- Capture icon path when available.
- Improve DB save/load error visibility in logs.

**Phase 2.5: Repos + Provenance (Current)**
- Keep AIOS-managed PPAs in a local DB with conservative provenance.
- Show provenance-aware warnings for PPA removal (installed packages only).
- Add optional “rewind readiness” classification (repairable/risky/unknown) without taking action.

**Phase 3: Launcher and Icon Truthfulness**
- Ensure launcher creation uses accurate display names and resolves binary names reliably.
- Avoid creating duplicate launchers when packages already provide desktop entries.

**Phase 4: Install Contract (Pipeline Stages)**
- Define and implement explicit stages for each backend:
- inspect
- preflight
- install
- normalize
- verify
- register

**Phase 5: GUI / Software Center Integration**
- Define a minimal API surface for a GUI to query installed apps and install status.
- Provide safe export of installed app metadata.

**Phase 6: Extend Feature Coverage**
- Continue AIOS Hub feature extraction for apps, updates, and repos using the shell / features / services split.
- Add search and navigation patterns that can span installer, apps, repos, and updates.
- Keep shell ownership limited to navigation, layout, modals, notifications, and dispatch.
- Treat external AIOS tools as potential Hub modules only when they expose a clean reusable backend/service boundary.
- Prefer thin Hub integrations over embedding legacy GUI surfaces directly.

**Future Launch / Deep-Link Architecture**
- Support direct launch into specific Hub targets such as:
- `settings:about`
- `settings:wifi`
- `settings:display`
- `package-manager:updates`
- `usb`
- First implementation should be CLI target parsing only, for example:
- `aios-hub --open settings:about`
- `aios-hub --open settings:wifi --focused`
- `aios-hub --open package-manager:updates`
- Launch targets should encode:
- module
- subpage/category/tab/tool target
- presentation mode (`full hub` vs `focused`)
- sidebar visible/hidden
- Initial implementation should remain documentation/architecture-led and avoid immediate Waybar or hotkey coupling.
- Waybar integration, global hotkeys, and deeper daemon/app trigger paths should wait until the CLI target contract is stable and the shell/feature ownership is clean.

**Launch System v1 (Implemented)**
- A first real Hub launch system now exists.
- Current supported user-facing commands:
- `hub`
- `hub about`
- `hub wifi`
- `hub display`
- `hub update`
- `hub usb`
- `hub <target> --focused`
- `hub <target> -F`
- Current v1 behavior:
- normal launch opens full Hub with the sidebar visible
- targeted launch opens the requested module/page
- focused mode starts with the main sidebar hidden
- returning to normal Hub navigation reveals the sidebar again
- Expansion rule:
- add new launch targets only when the destination is a stable real route
- keep launch resolution in shell/feature boundaries
- do not move ad hoc string routing into `ui.rs`
- Product role:
- this launch system is backbone infrastructure for future Waybar triggers, hotkeys, scripts, and AI-triggered opens

**Phase 7: Extend Installer Backends**
- Wire DB persistence for each backend with correct `BackendMeta` and profiles.
- Implement clear uninstall plans for each backend.
- Do not grow backend support without lifecycle ownership; unmanaged “install only” paths are not the target quality bar for long-term Package Manager support.

**Phase 8: Optional Install Guidance (Using Existing Profiles)**
- Use `InstallProfile` data to provide optional, explicit guidance about source trust and tradeoffs.

**Longer-Term Hub Features**
- snapshots / rollback
- settings
- recorder
- display
- theme
- repair

**Future Hub Tool Direction: Recorder**
- `aios-recorder` is a valid future Hub tool/module candidate.
- It should not be onboarded by embedding its existing GTK/glass UI directly into Hub.
- First step should be a small prep refactor in `aios-recorder` to expose reusable recorder/backend logic.
- The Hub-side recorder should then be a thin keyboard-first module built on that boundary.

**Planned Settings Module**
- Settings is the planned premium machine-control center inside AIOS Hub, not a generic options page.
- Internal layout direction:
- 30% left category pane
- 70% right detail/content pane
- The About page should be implemented as a fastfetch-style machine identity page, not a boring legal/system page.

**Planned Settings Categories**
- Identity / System: About, Updates, Restore / Backup, Recovery, Logs / Diagnostics
- Intelligence: AI, Search, Automations, Privacy / AI permissions
- Personalization: Themes, Appearance, Lock Screen, Notifications, Sound
- Hardware: WiFi, Bluetooth, Display, Power, Input Devices
- Productivity: Clock / Alarms, Calendar Integrations, Todos, Language / Region
- System Behavior: Installer, Default Apps, Startup Apps, Accounts, Security

**Settings Interaction and Integration Rules**
- Keep Settings keyboard-first and search-ready from the start.
- Hub search should eventually be able to discover both settings categories and specific settings/actions.
- Settings should work as the premium control center surface while still respecting specialized tools such as `aios-net` and the display tool.
- Do not force duplication of specialized tooling when Settings can route into or coordinate with an existing dedicated surface.

**Global Interaction Charter Direction**
- AIOS Hub should converge on one shared human control language across modules and tools.
- Arrow keys are for navigation first.
- Landing on an item means arrival, not edit.
- Enter is the main doorway into open/edit/confirm states.
- Enter may also toggle a clearly focused toggle row when no deeper edit state is needed.
- Esc is back/cancel only and should never be the main destructive path.
- Directional hierarchy should stay consistent:
- `Up/Down` move through items
- `Right` goes deeper
- `Left` goes outward
- Tabs are for sibling views inside a tool.
- Package Manager is the current canonical sibling-view model for this.
- If a tool has multiple same-level pages, prefer visible top tabs over hidden internal modes.
- `Tab` = next tab, `Shift+Tab` = previous tab.
- Arrow keys should remain row/pane navigation by default rather than tab switching.
- Value mutation belongs in explicit edit states such as pickers, prompts, sliders, or focused editors.
- `t` remains the dedicated toggle shortcut.
- `o` means open.
- `Space` should default to multi-select where supported.
- `r` is explicit refresh/resync where appropriate, not a substitute for live eventful workflows.
- Colors should follow one shared safety language:
- green = safe/editable/healthy
- orange = caution/pending/privileged/scanning
- red = advanced/risky/destructive
- The detailed source of truth for this contract lives in the 1SOT and future tool work should align to it incrementally instead of inventing local control grammars.

**Recommended Settings Implementation Order**
1. About, Updates, Logs / Diagnostics.
2. Display, WiFi, Bluetooth, Power.
3. Themes, Appearance, Notifications, Sound.
4. Installer, Default Apps, Startup Apps, Accounts, Security.
5. AI, Search, Automations, Privacy / AI permissions.
6. Restore / Backup, Recovery, Clock / Alarms, Calendar Integrations, Todos, Language / Region.

**Current Settings Focus State**
- Settings focus-routing checkpoint:
- Settings uses an explicit category-pane/detail-pane focus model.
- From category focus, `Right` or `Enter` must enter/load the selected live Settings page.
- From detail focus, `Left` or `Esc` must return to the category pane unless a deeper modal/editor owns the key first.
- This routing is shared Settings behavior, not a Power-specific behavior.

**Current Settings Freshness State**
- About, WiFi, Display, Power, Clock / Alarms, and Language / Region currently load truthful snapshots on entry and on explicit force resync.
- Clock / Alarms additionally updates its displayed local clock while active without running backend commands per tick.
- Bluetooth has temporary live-like scan-window polling during an active scan workflow and BlueZ signal-triggered debounced refresh while the Bluetooth page is active and not scanning.
- `r` means force resync/snapshot reload; it is not the long-term freshness mechanism.
- Target live behavior should come from service-owned event sources feeding typed app events into feature state.
- Settings presentation should stay calm and control-first: primary controls lead, diagnostics stay secondary.
- Language / Region and Clock / Alarms now follow that direction more explicitly without changing backend behavior.
- The Settings category pane stays stable; narrow-width adaptation happens inside the detail pane.

**Current Clock / Alarms Page State**
- Clock / Alarms is now live as a first-pass Settings page.
- Current implemented capabilities:
- local date/time display ticks while the Clock / Alarms page is active; this is mechanically implemented, and visible ticking should be manually confirmed later if needed
- timezone, clock sync, and NTP context are snapshot-backed through the existing time/region service
- `r` refreshes the context snapshot
- alarm status is truthful but informational: alarms are not configured yet
- Backlog after the current phase:
- alarm creation/editing
- alarm storage
- scheduler/background wake behavior
- notification delivery and sound policy

**Current Language / Region Page State**
- Language / Region is now live as a Settings page with timezone and time sync as its first interactive controls.
- Current implemented capabilities:
- timezone picker / setter through `src/services/time_region.rs`, backed by `timedatectl list-timezones` and `timedatectl set-timezone`
- NTP/time-sync toggle through `src/services/time_region.rs`, backed by `timedatectl set-ntp`
- authentication and command output are captured/sanitized before reaching Settings UI/status text
- read-only system time, RTC time, RTC local-timezone flag, clock sync, and NTP summary from `timedatectl` when available
- locale/language summary, including measurement locale, from environment variables, `localectl`, `/etc/locale.conf`, and `/etc/default/locale` when available
- X11 layout and VC keymap summary from `localectl` when available
- source availability reporting for unavailable commands or files
- Current Language / Region architecture notes:
- system discovery lives in `src/services/time_region.rs`
- Settings-owned Language / Region state lives in `src/features/settings/state.rs`
- Language / Region rendering lives in `src/features/settings/view.rs`
- timezone mutation goes through the service boundary; view code does not shell out
- timezone choices are validated from `timedatectl list-timezones`; arrows navigate, `Enter` opens/confirms, and `Esc` cancels
- time-sync mutation goes through the service boundary; `t` toggles the Time sync row using `timedatectl --no-ask-password set-ntp true|false`
- Settings treats timedated/timedatectl as the authority for NTP state and does not assume `systemd-timesyncd`
- systems without a configured NTP service should report time sync as unavailable instead of leaking backend command output
- `r` remains force resync after mutation or external changes
- Backlog after the current phase:
- locale/language picker / setter with distro-aware locale generation contract
- keyboard layout control with clear console/X11/Wayland scope
- RTC local timezone mutation remains deferred because it has broader system clock side effects

**Current Bluetooth Page State**
- Bluetooth is now live as a real Settings page.
- Current implemented capabilities:
- BlueZ-backed adapter status
- adapter power control
- discoverable and pairable controls
- scan start/stop with live polling during the scan window
- first BlueZ D-Bus change watcher with a proven Adapter1/Device1 PropertiesChanged path
- debounced active-page background refresh from BlueZ change signals when scan is not active
- paired-device connect/disconnect
- paired-device trust toggle
- nearby-device pairing through the active/default BlueZ agent when available
- Current Bluetooth architecture notes:
- BlueZ interaction lives in `src/services/bluetooth.rs`
- Settings-owned Bluetooth state lives in `src/features/settings/state.rs`
- Bluetooth rendering lives in `src/features/settings/view.rs`
- Devices / Files / Advanced are visible sibling page tabs.
- Backlog after the current phase:
- ObjectManager InterfacesAdded/InterfacesRemoved handling is intended/conservative but still needs captured validation before being treated as proven.
- incremental BlueZ state reducers and signal-driven discovery replacement are deferred; scan polling remains the temporary discovery refresh model.
- in-app pairing agent / confirmation flow
- file transfer / OBEX flows; the Files tab should remain honest until AIOS Hub owns transfer acceptance, destination, and progress UX
- real-device validation across keyboard, headphones, phones, and unknown devices
- UI overflow/scroll polish for long device lists and long device names

**Current Power Page State**
- Power is now live as a real Settings page.
- Current implemented capabilities:
- battery state
- AC adapter state
- power profile read/switch through `power-profiles-daemon`
- battery-care threshold control on supported hardware
- truthful capability-gated controls only when the machine actually exposes them
- Current Power architecture notes:
- battery-care uses a combined truth model
- UPower `ChargeThresholdEnabled` determines whether battery protection is active
- sysfs threshold files determine the configured start/end threshold pair
- UPower cached threshold values are not treated as authoritative current config when thresholding is disabled
- UPower battery/line-power PropertiesChanged signals now mark Power changed/stale through the typed app event path
- active Power-page signals trigger a debounced background refresh without closing dialogs or overwriting staged battery-care edits
- visible real-hardware Power live update behavior still needs stronger manual validation; current confidence is code/build/test level unless captured logs or Rob confirmation are available
- global/shared live cache, sysfs watching, power-profiles-daemon watching, and broader coalescing are intentionally deferred; `r` remains the force-resync path
- no fake universal power controls should be added for unsupported machines
- Backlog after the current phase:
- lid-close behavior
- suspend timeout
- display blank timeout
- battery health trends
- vendor extras
- visual polish

**Future: Aisa / AppStream Metadata Cache (Not Implemented)**
- Build a local app metadata cache for Aisa from AppStream plus AIOS-managed app metadata.
- Use it for recommendations and app discovery.
- Refresh on demand or via a scheduled timer, not every login by default.
