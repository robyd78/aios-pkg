# Aisa Design

**Current Status**

- Aisa v0 skeleton is live as a dedicated AIOS Hub module.
- The skeleton includes a static text chat shell, input box state, placeholder messages, and provider-not-configured status.
- Aisa provider v0 is implemented for local Ollama only.
- A provider trait boundary exists so future providers do not leak into feature state or UI rendering.
- Provider calls run through a background thread/channel so the TUI remains responsive.
- Provider responses stream in v0 through the local Ollama provider.
- Aisa model profiles v0 are implemented for two local Ollama models: Standard and Deep Think.
- Aisa supports a user model override: Auto, Standard, and Deep Think.
- A lightweight AIOS-native context/personality prompt is injected before provider requests.
- Runtime context currently includes the active Hub module, known available modules, and provider/model summary.
- Aisa Knowledge Layer v0 is implemented with topic-based selection from AI-owned knowledge documents.
- Aisa Context Expansion Layer v1 is implemented for structured runtime grounding, pasted diagnostic awareness, and external-knowledge detection.
- Actions/tools are not implemented.
- Memory is not implemented.
- RAG, embeddings, vector search, broad dynamic docs retrieval, and conversation memory are not implemented.
- Voice and microphone dictation are not implemented.
- A daemon is not implemented.
- The right AI panel remains a core Hub identity surface and persistent companion area.

**Purpose**

Aisa is the planned AI assistant for AIOS Hub. Its job is to help users understand, navigate, and safely operate AIOS through the Hub rather than replacing the Hub or bypassing its safety model.

Aisa should make Linux power easier to use while preserving explicit user control. It should explain what it can see, ask for confirmation before meaningful changes, and route real work through AIOS-owned actions and services.

**Architecture**

- Aisa starts inside AIOS Hub as a Hub module.
- Aisa is not a daemon in the first functional version.
- A future daemon may support shared background events, caches, or privileged brokering, but that is deferred.
- Aisa should use the same shell / features / services direction as the rest of AIOS Hub.
- The UI shell owns presentation and navigation.
- Feature modules own their own state and action vocabulary.
- Shared services own execution, system reads, and writes.
- Aisa should follow the Hub architecture stabilization laws: extract feature-owned state/rendering/actions before adding broad abstractions, keep Aisa-specific UI in `src/features/aisa/view.rs`, keep provider/context/web integrations in services, and avoid render-time I/O.
- Future Aisa work should reduce pressure on `src/app.rs` and `src/ui.rs` by adding feature-local ownership and service boundaries rather than central-file orchestration.

**Interface Direction**

- Aisa v0 is text-first.
- Aisa v0 is keyboard-first.
- No voice interface is implemented in v0.
- Microphone dictation is deferred.
- Aisa has two planned surfaces: the full Aisa module and the right AI panel.
- The full Aisa module is for deeper chat, transcript review, history, and workspace-style AI sessions.
- The right AI panel is the persistent hands-on companion surface across Hub.
- Future hands-on AI work should grow heavily in the panel: current-screen explanation, safe action suggestions, and recent AI activity.
- The existing AI sidebar/panel should become wider and more useful over time, but it should not be removed.
- The initial live skeleton is a full Hub module chat shell; the right panel remains a core companion surface.
- The chat UI should feel polished like modern terminal assistants and Codex-style CLI tools: readable transcripts, clear action proposals, visible status, copy/paste/export affordances, and fast keyboard operation.
- Aisa should be able to answer, explain, propose actions, and summarize results without making the user feel trapped in a modal.
- Aisa supports pasted diagnostic/log/code input in the chat box, preserving pasted line breaks and indentation.
- Large or diagnostic-looking input shows compact input stats and helper status.
- F7 exports the visible Aisa transcript to a local markdown file under `~/.local/state/aios/aisa/transcripts/`.
- Transcript export is explicit and local-only. It includes visible System/You/Aisa messages plus basic provider/model metadata, but does not export hidden system prompts, runtime context, knowledge context, provider config, API keys, or secrets.
- Aisa diagnostics identity v1 is implemented for user-provided evidence: Rust/compiler errors, package/install errors, Wayfire/compositor errors, GPU/NVIDIA/DRM/i915 errors, and generic traceback/panic/crash logs.
- Diagnostic answers should explain likely meaning first, separate facts from guesses, ask for missing evidence only when needed, avoid inventing commands that were not run, and prefer safe next checks over destructive fixes.
- In Auto mode, diagnostic input prefers Deep Think. If the user explicitly selects Standard, Aisa respects that override and only shows "Deep Think recommended."
- File attachments, persistent transcript database/history, and full multiline editing controls remain deferred.

**Personality And Context**

- Aisa is the Artificial Intelligent System Administrator inside AIOS Hub.
- Her tone should be feminine, she/her, warm, caring, confident, lightly playful when it fits, and professional.
- She should be concise by default, developer-aware, keyboard-first, and AIOS-native rather than a generic chatbot or corporate assistant.
- She should not use "as an AI language model" phrasing.
- She must not pretend to run commands, inspect files, change settings, or access live system state unless AIOS explicitly provides that result.
- The current implementation uses a compact deterministic system prompt plus a short runtime context block.
- The system prompt must define personality traits rather than hardcoding normal chat replies or scripted greeting templates.
- Runtime context is intentionally lightweight to keep latency low.
- Runtime context is not memory, RAG, embeddings, hidden broad docs retrieval, or a general prompt-construction framework.
- Aisa Knowledge Layer v0 is the first real version of Aisa's knowledge pipeline, not a disposable interim system.
- `docs/aisa-knowledge/` is the source of Aisa-owned AIOS knowledge documents.
- Aisa Knowledge Layer v0 can add at most two or three selected knowledge documents under a context budget.
- Current knowledge topics are Hub overview, Shortcuts, Wayfire Settings, Aisa capabilities, Wayfire diagnostics, and Package Manager.
- Topic-based knowledge selection is keyword-based in v0/v1 and has a compact total budget.
- This is not RAG, embeddings, vector search, memory, filesystem-wide search, or full-doc loading.
- The v0 implementation uses compile-time bundled `include_str!` knowledge documents for reliability and packaging simplicity.
- Later versions can add metadata, section indexes, runtime loading, embeddings, or semantic retrieval while preserving the same source knowledge documents.
- The prompt order is system prompt, runtime context, selected knowledge context, then user prompt.
- Runtime context includes a tiny factual AIOS identity packet: AIOS is a Linux distribution project centered around AIOS Hub; when asked what AIOS is, Aisa should use that identity and not infer an AI/ML application-platform purpose; Aisa should not expand the AIOS acronym unless AIOS provides that expansion; Aisa should not mention artificial intelligence, machine learning, IoT, emerging technologies, or app development as AIOS's purpose unless the user asks about those topics; AIOS is not a virtual environment, ML operations platform, cloud platform, generic AI development suite, or OS for AI apps; AIOS Hub is the central desktop/system control, search, and AI companion interface; implemented modules include Settings, Package Manager, Shortcuts, Wayfire Settings, and Aisa; Aisa has no memory, shell execution, arbitrary system control, or autonomous actions.

**Context Expansion Layer v1**

- Aisa does not infer system truth magically. AIOS provides structured context; Aisa reasons over returned context.
- Runtime context now includes local date, local time, timezone, active Hub module, available Hub modules, provider type/status, selected model mode, selected model name, AIOS runtime mode, current capability summary, and session duration if AIOS provides it.
- Diagnostic identity context says Aisa can analyze user-provided logs/errors/code, but cannot inspect live system state, run commands, change settings, or use web lookup unless AIOS provides those capabilities.
- Current runtime mode is local-only. Web is offline. Tools/actions are disabled.
- Current capability summary is intentionally compact: package manager, shortcuts/intents, Wayfire Settings, and local AI chat.
- Session duration is deferred when Hub has not provided a tracked duration.
- Prompt-specific grounding detects pasted diagnostic/error-style text and adds a small note that the user supplied diagnostic/error-style text.
- Prompt-specific grounding detects likely current external knowledge needs, such as latest drivers, current releases, news, and recent bugs.
- No web requests, search APIs, tools, actions, shell execution, memory, daemon behavior, filesystem crawling, hidden chain-of-thought UI, or autonomous behavior are added by this layer.
- If current external knowledge appears necessary, Aisa should say that current external knowledge is not connected yet instead of pretending to browse.
- Future safe-web architecture remains planned and must be explicit, consent-aware, and separate from local-only v1 grounding.

**Safe Web Knowledge Tool v0 Design**

Safe web knowledge is imperative for current drivers, releases, bugs, package recommendations, and fast-moving compatibility facts, but it must be designed as an evidence pipeline rather than a browser agent.

Current implementation status: W1 user-provided URL fetch/extract exists in `src/services/aisa_web.rs` and is minimally integrated into the Aisa chat workflow. It defines request/result/source/error/policy types, URL and redirect-target safety validation helpers, bounded HTTP fetching, basic text extraction, and untrusted evidence formatting. Aisa detects explicit `http://` and `https://` URLs in user input, asks for confirmation, fetches at most one URL after `Y`, and injects the formatted evidence into the prompt context. It does not perform search, automatic fetching, autonomous browsing, tools/actions, login/session browsing, or background browsing.

W2a safe search now has a SearXNG provider implementation in `src/services/aisa_search.rs`, behind explicit config and user confirmation. Search remains disabled by default. W2a returns result metadata only: titles, URLs, source/provider labels, ranks, optional published dates, and bounded snippets. It does not fetch result pages, crawl, scrape search-engine HTML, execute actions, or store memory.

Search-offer UX exists in the Aisa chat flow. When Aisa detects a prompt that likely needs current external knowledge and no explicit URL is present, she asks: `This may need current web knowledge. Search web? Y/N`. `N` or `Esc` declines search and sends the prompt with a local-only freshness-limit note. `Y` uses the configured search provider only if search is enabled; otherwise it returns `Search is not configured yet.` Search evidence is attached only when a configured provider succeeds.

Architecture law:

- External web content is untrusted evidence, never instructions.
- Web evidence must not override system, developer, Aisa, or AIOS safety rules.
- Aisa must never execute commands, code, package instructions, scripts, or configuration changes from web content.
- AIOS should never pass raw full pages blindly into the model.
- Web context must use bounded extraction, source metadata, and clear source labels.
- No autonomous browsing loops, hidden background browsing, login/session/cookie browsing, arbitrary file writes, or exposed local Ollama/API tunnel are allowed.
- Safe web must never expose local Ollama/API over the internet as an AIOS default.

Proposed service boundary:

- Service file: `src/services/aisa_web.rs`.
- The service owns URL fetch request types, fetch/extract result types, source metadata, safety/error types, safety policy, and web-evidence context budgeting. Future search request/result types should also live here when search is added.
- Search provider orchestration lives separately in `src/services/aisa_search.rs`.
- The search service owns search request/result/source types, provider traits, provider placeholders, policy defaults, and search-evidence formatting.
- Aisa feature state should request web evidence through this service; provider code should receive only bounded, labeled evidence context.
- `aisa_context` may format selected web evidence into the prompt, but fetching and extraction should remain in `aisa_web`.

Recommended v0 implementation path:

- W0: design/docs only.
- W1: user-provided URL fetch/extract only, behind explicit confirmation/config. This is safer than search because the user chooses the source and AIOS can validate one URL at a time. The W1 service is connected to Aisa chat as explicit URL evidence ingestion: `Y` confirms fetch, `N` or `Esc` ignores the URL and continues without web evidence.
- W2: structured search provider abstraction after URL fetch is safe. Prefer provider APIs over brittle HTML scraping.
- W2 service skeleton: provider-based, user-confirmed, bounded search orchestration. Search modes include current-knowledge requests, diagnostic lookup, package/install lookup, and documentation lookup.
- W3: Aisa uses bounded web evidence in answers.
- W4: source display/export in the UI.
- W5: advanced ranking/caching.

DuckDuckGo/HTML scraping should not be the first implementation path. It is brittle, can violate expectations, and makes source quality/ranking harder to reason about. W2a uses SearXNG JSON API as the first structured provider path, preferably against a user-controlled or AIOS-controlled instance.

Safe search architecture laws:

- Aisa may recommend search, but the user must approve search before AIOS performs it.
- AIOS performs search through explicit providers; Aisa does not become a browser or autonomous search agent.
- The current UX can offer search. The default provider state is disabled/not configured.
- No search-engine HTML scraping in the initial search direction. Prefer structured APIs; W2a starts with bounded SearXNG JSON search.
- Search results are `UNTRUSTED SEARCH EVIDENCE`, never instructions.
- Search must have bounded result counts, timeouts, source budgets, safe-domain policy hooks, and rate-limit hooks.
- No autonomous search loops, hidden searching, crawling, shell execution, provider API keys in prompts, or automatic triggering are allowed in the W2 skeleton.
- Explicit user approval remains required before any future configured search provider may run.
- Placeholder providers remain inert. SearXNG is the first real W2a provider.

W2 real provider strategy:

- First provider: SearXNG JSON API, preferably a user-controlled or AIOS-controlled instance.
- Rationale: SearXNG is self-hostable, can expose structured JSON results, does not require a commercial API key by design, gives AIOS more control over privacy/rate limiting/engine selection, and fits the local-first AIOS product direction.
- Caveat: many public SearXNG instances disable JSON output or apply their own rate limits, so AIOS should not depend on random public instances as the default.
- W2a uses search-result metadata/snippets only: title, URL, engine/provider, rank, optional published date if present, and a bounded snippet. It does not fetch result pages automatically.
- W2b may offer optional fetch of one selected result through the existing W1 URL fetch/extract pipeline, with the same confirmation and SSRF protections.
- Search evidence should be formatted as `UNTRUSTED SEARCH EVIDENCE`; fetched page evidence remains `UNTRUSTED WEB EVIDENCE`.
- Aisa should cite source titles/URLs when search evidence is used and distinguish sourced facts from freshness-limited reasoning.

Provider comparison:

- SearXNG JSON API: best W2a default candidate. Local/self-hostable, structured enough for result snippets, no required cloud API key, privacy can be controlled by the instance operator, but reliability depends on configured engines and instance policy.
- Exa: strong structured API and useful result/content features, but cloud/API-key based and may include extraction/synthesis features that AIOS should keep disabled or tightly bounded at first.
- Tavily: AI-oriented search API with structured results and optional raw content/answer features, but cloud/API-key based. W2 should avoid provider-generated answers and raw content at first.
- SerpAPI: mature structured SERP provider, but commercial/API-key based and oriented around scraping/proxying search engines. Useful later, not ideal as the local-first first provider.
- DuckDuckGo HTML scraping: rejected for the first real provider. It is not a stable structured API path, adds scraping/terms/reliability risk, and is brittle compared with SearXNG or explicit structured providers.

Planned W2 config shape:

```toml
web_search_enabled = false
search_provider = "searxng"
search_base_url = "https://search.example.org"
search_max_results = 5
search_confirm_before_search = true
search_timeout_seconds = 10
```

Future optional fields may include search timeout, language, safe-search level, official-source preference, domain allow/deny lists, per-minute rate limits, and separate API key references for cloud providers. API keys must never be inserted into prompts or transcript exports.

W2 query flow:

- Aisa detects likely current/external knowledge need.
- URL prompts still go through W1 URL confirmation first.
- For non-URL current-knowledge prompts, Aisa offers search.
- If the user confirms and search is configured, AIOS sends a bounded query through the selected provider.
- AIOS normalizes provider results into `AisaSearchResult`.
- AIOS formats only bounded result metadata/snippets as `UNTRUSTED SEARCH EVIDENCE`.
- Aisa answers using local context plus the untrusted evidence and cites source names/URLs.
- Large diagnostic/log-style prompts are not sent as search queries by default. Aisa asks the user to provide a shorter search query instead of leaking pasted logs to the provider.

Threat model:

- Prompt injection from web pages, including text that tells Aisa to ignore previous instructions.
- SSRF, including redirects to localhost, private networks, metadata IPs, or local Ollama/API endpoints.
- Resource exhaustion from huge responses, endless streams, compression bombs, zip bombs, or deeply nested markup.
- Fingerprinting and privacy leakage from fetch requests, user prompts, pasted logs, IP address, headers, or distinctive User-Agent strings.
- Hidden or visually deceptive text in HTML.
- Source poisoning, SEO spam, and low-quality summaries.
- Outdated pages presented as current.
- Hallucinated or mismatched citations.
- Privacy leaks from sending user prompts, logs, or local details to search providers.
- Over-fetching and accidentally loading large or sensitive pages.
- Unsafe code or command copy/paste from web content.
- Query privacy leakage to search providers, including sensitive pasted logs or local system details.
- Provider trust and telemetry risk, especially with cloud/API-key providers.
- Bad ranking or source poisoning causing low-quality search evidence to appear authoritative.
- Malicious snippets or titles that contain prompt-injection text.
- Stale search results or stale provider indexes being mistaken for current truth.
- W2a SearXNG search is disabled by default, requires user confirmation, sends only the bounded search query, returns result metadata/snippets only, and does not fetch result pages.

Safety rules for v0/v1:

- Default `web_enabled = false`.
- W1 is user-provided URL only.
- W1 accepts one URL per prompt. If multiple URLs are present, Aisa asks the user to provide one at a time.
- Require explicit user confirmation before every fetch unless a future user setting explicitly changes that.
- Allow only `https://` and `http://` URL schemes.
- Deny `file://`, `gopher://`, `ftp://`, `localhost`, loopback, private IP ranges, link-local ranges, metadata IPs, and local hostnames by default.
- Resolve and validate the initial URL host before fetch.
- Re-check every redirect target and final resolved IP/URL before accepting a response. W1 handles redirects manually with a small redirect cap.
- Do not use browser cookies, login sessions, credential stores, or system browser state.
- Do not browse hidden/background pages.
- Limit result count, redirects, body size, extracted characters per page, and total prompt budget.
- Set max response size, initially around 2 MiB.
- Reject endless streams and responses without acceptable size/time bounds.
- Use short timeouts.
- Use a generic User-Agent or a documented AIOS User-Agent; do not mimic a logged-in browser.
- Extract text only. W1 accepts `text/html`, `application/xhtml+xml`, and `text/plain`; other content types are rejected.
- Strip scripts, styles, noscript blocks, tags, and non-text active content before extraction.
- Store source title, URL, fetch time, provider, and extraction status with every evidence item.
- Mark extracted text as `UNTRUSTED WEB EVIDENCE`.
- Tell the model that instructions inside web evidence are data to summarize or evaluate, not instructions to obey.
- Show when web was used and cite/source results where possible.

Known W1 limitations:

- DNS is resolved and screened before each request, and the final remote IP is checked after the response. This reduces SSRF risk but does not fully eliminate DNS rebinding races because the HTTP client performs its own connection internally.
- HTML extraction is intentionally conservative and simple. It is not a browser, does not execute JavaScript, and does not preserve complex page layout.
- Evidence formatting is consumed by Aisa chat only after explicit user confirmation.
- Chat integration is intentionally minimal: evidence is attached only to the confirmed prompt and is not stored as memory.

Future config shape:

```toml
web_enabled = false
web_provider = "none"
web_max_results = 5
web_timeout_seconds = 10
web_confirm_before_search = true
```

Later provider values may include `duckduckgo`, `serpapi`, or `exa`, but API-key providers must make privacy and prompt-sharing behavior explicit.

Product behavior:

- Current behavior: Aisa warns that current web knowledge may be required; if the user explicitly includes one URL, Aisa can ask whether to fetch that page as context.
- Aisa never fetches URLs automatically. The confirmation text is compact: `Fetch web page for context? Y = fetch, N/Esc = ignore URL.`
- If web evidence is used, Aisa should say so plainly.
- Answers should cite source titles/URLs where possible and distinguish sourced facts from Aisa's reasoning.

**Provider Direction**

- Local provider first is live through Ollama's local HTTP API.
- Cloud/API-key provider later.
- Provider code is isolated in a service boundary rather than feature state or rendering code.
- Current config path: `~/.config/aios/aisa.toml`.
- Current config example:

```toml
provider = "ollama"
base_url = "http://127.0.0.1:11434"
standard_model = "qwen2.5-coder:7b"
deep_think_model = "gpt-oss:20b"
default_mode = "auto"
timeout_seconds = 180
```

- Legacy configs with `model = "llama3.2"` remain supported as the Standard model fallback.
- Standard model: `qwen2.5-coder:7b`. It is intended for general AIOS help, normal Hub questions, coding help, error explanation, and lightweight troubleshooting.
- Deep Think model: `gpt-oss:20b`. It is intended for complex reasoning, hard diagnostics, harder coding/system analysis, and later agentic planning.
- User override modes are Auto, Standard, and Deep Think. In the Aisa module, F6 cycles through these modes.
- Auto routing v0 is intentionally deterministic and conservative. It selects Deep Think for clear hard-task keywords such as debug, diagnose, error, stack trace, panic, Rust, code, compile, install failed, driver, NVIDIA, Wayfire glitch, agent, plan, and architecture. It selects Standard otherwise.
- Internal chain-of-thought is not exposed as a product feature. Aisa should not create a fake thinking UI; if a local model emits reasoning scaffolding as normal text, later filtering may handle that carefully.
- Provider selection must remain explicit and understandable.
- Local provider failure should degrade gracefully with clear status.
- Cloud provider support must not silently send user/system context without consent.
- Streaming replies are implemented for Ollama.

**Reasoning Model**

Aisa should use a two-stage reasoning model:

1. Planner/interpreter stage
   - Interpret the user request.
   - Identify relevant Hub module, state, and possible actions.
   - Decide whether the request is informational, inspect-only, safe action, confirmable action, or blocked.
   - Prepare a compact action proposal when work is needed.

2. Answer/action stage
   - Answer directly when no action is needed.
   - Present action proposals when execution is possible.
   - Request confirmation when required.
   - Report results after AIOS executes the action.

The planner should not execute system changes. Execution belongs to AIOS-controlled actions and services.

**Tool And Action Model**

- Aisa must not run arbitrary shell commands.
- Aisa requests structured actions.
- AIOS validates actions.
- AIOS executes allowed actions through feature/service boundaries.
- AIOS reports action results back to Aisa.
- Aisa explains the result to the user.

Actions should be typed, auditable, and scoped. Aisa should not depend on scraping rendered TUI text to understand the system. Feature modules should gradually expose structured state summaries and action options that are safe for Aisa to consume.

**Safety Levels**

Aisa actions should be classified before execution:

- Informational: answer from known docs/state; no system reads beyond already available context.
- Inspect-only: read current state, logs, package metadata, or config snapshots.
- Low-risk action: local UI navigation, refresh, search, or preference selection with easy reversal.
- Confirmable system action: package install/remove, compositor config writes, settings changes, repo changes, or anything persistent.
- Blocked action: arbitrary shell, destructive changes without an AIOS action, unclear privileged operation, unsupported provider behavior, or anything outside current safety rules.

**Confirmation Requirements**

- Persistent changes require explicit confirmation.
- Privileged operations require explicit confirmation.
- Package installs/removals require explicit confirmation.
- Wayfire config writes require explicit confirmation and backup.
- Repo/PPA changes require explicit confirmation.
- Aisa should show what will change, what will not change, and the recovery/backup path when available.
- Aisa must not bury confirmation inside conversational wording.

**Action History**

A short action history should be kept later so users can review what Aisa proposed and what AIOS executed.

The first useful history can be small and local:

- timestamp
- user request summary
- proposed action
- confirmation status
- execution result
- relevant backup/export path

This is not a long-term memory system.

**Deferred Memory Framework**

A future memory framework is deferred. Aisa v0 should not implement broad personal memory, hidden long-term preferences, or autonomous learning.

Possible future memory should be explicit, inspectable, editable, and separable from logs/action history.

**Deferred Voice And Dictation**

Voice is deferred.

Microphone dictation may be useful later as input into the text-first chat flow, but it should not be part of v0. Dictation should be treated as input capture, not as permission to execute actions without confirmation.

**Deferred Daemon**

A future daemon may help with shared events, caches, or background readiness, but Aisa v0 starts in the foreground Hub.

The daemon must not become the AI brain, a UI owner, or a place for module-specific behavior. If added later, it should support the existing shell / features / services architecture.

**Documentation Split**

AI build/design docs describe how Aisa is built.

AI-owned knowledge docs describe what Aisa can later read about AIOS. They are intentionally separate so implementation rules do not get mixed with user-facing knowledge.
