# Agentfärdigheter från mattpocock/skills

Alla mappar här kommer från https://github.com/mattpocock/skills, commit
`fe3b143d813e0d9f0b22531e4e4c5f239745d643`, och står under MIT-licensen i
`LICENSE` (Copyright (c) 2026 Matt Pocock).

De installerades med upstreams egen installerare, som kopierar filerna hit och
skriver `skills-lock.json` i repots rot:

```sh
npx skills@latest add mattpocock/skills -a cursor --skill '*' -y
```

Uppdatera med `npx skills@latest update -p -y` och kör `add`-kommandot igen för
att få med nya färdigheter. Byt sedan commit-SHA ovan mot den i `skills-lock.json`.

Alla färdigheter installerades, även de som upstream kallar `misc` och
`in-progress`. Kör `/setup-matt-pocock-skills` en gång innan de andra
ingenjörsfärdigheterna används.
