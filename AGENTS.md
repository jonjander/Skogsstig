# AGENTS.md

Skogsstig is a browser game written in Rust and compiled to single-threaded WebAssembly (`wasm32-unknown-unknown`, no shared memory, no special headers). `build.sh` builds it into `docs/`, and GitHub Pages serves that from `main` on every push. Don't hand-edit `docs/`.

Write code, identifiers and agent config in English. Write player-facing text and human docs such as `README.md` in Swedish.

Agent skills from [mattpocock/skills](https://github.com/mattpocock/skills) live in `.agents/skills/`. See `.agents/skills/UPSTREAM.md` for their source and how to update them.

## Agent skills

### Issue tracker

Issues live in GitHub Issues on `jonjander/Skogsstig`, used through the `gh` CLI. See `.agents/docs/issue-tracker.md`.

### Triage labels

The five default labels, unchanged: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `.agents/docs/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` at the repo root, ADRs in `.agents/adr/` (not `docs/adr/`, because `docs/` is the published site). See `.agents/docs/domain.md`.
