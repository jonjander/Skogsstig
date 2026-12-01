# Domain Docs

How the engineering skills should consume this repo's domain documentation when exploring the codebase.

## Before exploring, read these

- **`GLOSSARY.md`** at the repo root.
- **`.agents/adr/`**: read ADRs that touch the area you're about to work in.

If any of these files don't exist, **proceed silently**. Don't flag their absence; don't suggest creating them upfront. The `/domain-modeling` skill (reached via `/grill-with-docs` and `/improve-codebase-architecture`) creates them lazily when terms or decisions actually get resolved.

## File structure

Single-context repo. ADRs live in `.agents/adr/`, not `docs/adr/`: in this repo `docs/` is the build output that GitHub Pages publishes, so `build.sh` and the Pages workflow own it. Wherever a skill says `docs/adr/`, use `.agents/adr/`.

```
/
├── GLOSSARY.md
├── .agents/adr/
│   └── 0001-<slug>.md
├── src/          ← Rust game code, compiled to wasm32-unknown-unknown
├── web/          ← page shell copied into docs/ by build.sh
└── docs/         ← generated site, served by GitHub Pages from main
```

## Language

Code, identifiers, `GLOSSARY.md` and ADRs are written in English. Player-facing text in the game and the repo's human docs (such as `README.md`) are written in Swedish. When a glossary term has a Swedish in-game name, give it next to the English term so the two stay linked.

## Use the glossary's vocabulary

When your output names a domain concept (in an issue title, a refactor proposal, a hypothesis, a test name), use the term as defined in `GLOSSARY.md`. Don't drift to synonyms the glossary explicitly avoids.

If the concept you need isn't in the glossary yet, that's a signal: either you're inventing language the project doesn't use (reconsider) or there's a real gap (note it for `/domain-modeling`).

## Flag ADR conflicts

If your output contradicts an existing ADR, surface it explicitly rather than silently overriding:

> _Contradicts ADR-0007 (event-sourced orders), but worth reopening because…_
