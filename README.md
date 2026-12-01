# Skogsstig

En första, spelbar prototyp. En landsväg, en skog, och en stig som slutar stämma.

Spela: https://jonjander.github.io/Skogsstig/

Sidan byggs och publiceras automatiskt vid varje push till `main`. Pages ska ha källan GitHub Actions.

> Gå inte in i den skogen, en gång gick en man in där. Han gick och gick men kom ingenstans, när han vände sig om för att gå tillbaka så fanns där ingen stig. När han vände sig om igen så fanns där ingen fortsättning heller.

## Tempo

Det börjar som en vanlig skog. Bilens lyktor, en lång väg, sedan träd. Oron kommer av att inget tycks stämma, och av att man tappar bort sig. Märken finns, men platsen håller inte ihop. Det obehagliga växer fram senare, inte vid de första stegen av vägen.

## Så spelar man

Klicka på **Börja gå** när skogen har laddat (runt 18 MB). På en dator tittar musen, `W A S D` går och håll `Shift` för att springa. På en telefon går vänster tumme och höger tumme tittar. Håll **Spring** eller dra tummen förbi kanten på spaken för att springa. Håll dig på stigen om du vill att den ska finnas kvar. Långt in bland träden räcker det att gå av och vända sig om. Smalare stigar slingrar genom skogen, och de som tappat bort sig kan hitta tillbaka på dem.

Ett dygn är runt 40 minuter, och natten är kort.

Kvaliteten anpassar sig efter hur fort enheten ritar: upplösning, skuggor, markväxter och detaljavstånd skruvas ner när bildrutorna blir långsamma och upp igen när det finns marginal. Lägg till `?fps=1` i adressen för att se bildfrekvens, bildtid och kvalitetsnivå. `?q=0` till `?q=5` låser en nivå.

Modeller, texturer och ljud är CC0 från Poly Haven, ambientCG och Kenney. Se `ASSETS.md`.

## Bygga

Behöver Rust med målet `wasm32-unknown-unknown` och `wasm-bindgen` 0.2.100.

```sh
rustup target add wasm32-unknown-unknown
./build.sh
```

`build.sh` lägger sidan i `docs/`. Därifrån kan den serveras som vanliga filer, utan delat minne och utan särskilda headers.

```sh
python3 -m http.server 8080 --directory docs
```

## Agentfärdigheter

`.agents/skills/` innehåller agentfärdigheter från [mattpocock/skills](https://github.com/mattpocock/skills), som Cursor läser in. Ursprung, licens och hur de uppdateras står i `.agents/skills/UPSTREAM.md`.

## Senare

Det här är en vandring, inte hela sagan. Kvar till en senare version: grinden och stegen vid masten, labyrinten i stugan, ett riktigt inventarium, och telefonen som något mer än en ruta utan täckning.
