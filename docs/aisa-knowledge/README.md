# Aisa Knowledge Layer

This folder is the source of Aisa-owned AIOS knowledge documents.

These files are not implementation code. They describe AIOS in user-facing, helpful language that Aisa can use to explain the system, guide users, and avoid inventing tool behavior.

Aisa Knowledge Layer v0 uses topic-based knowledge selection over small documents from this folder. It is the first version of the real Aisa knowledge pipeline, not a disposable prompt hack.

The v0 implementation bundles selected knowledge documents at compile time for reliability and packaging simplicity. It selects only relevant knowledge context under a prompt budget; it does not load every document for every request.

Later versions can add metadata, section indexes, runtime loading, embeddings, or semantic retrieval while keeping these source documents useful.

The Aisa Knowledge Layer is not RAG yet, not embeddings, not a vector database, not memory, and not full-doc loading.

The knowledge docs should eventually include:

- Hub overview
- Shortcuts and intents
- Wayfire Settings
- Settings pages
- Apps and install tools
- diagnostics and logging
- known limitations
- common workflows

Keep these docs concise, accurate, and current. If a behavior is planned but not implemented, say so plainly.

Aisa should use this knowledge internally when answering questions. It should not guess at actions, settings, or tool behavior that is not described by AIOS-owned docs or exposed through structured Hub actions.
