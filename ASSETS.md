# Tillgångar och licenser

Allt som laddas ner är CC0 (public domain). Ingen attribution krävs, men källorna står här så att de går att hitta igen.

`tools/assets/fetch.py` hämtar originalen till `tools/assets/.cache/` (ingår inte i repot). `tools/assets/build.py` gör om dem till `web/assets/` och `src/assets_gen.rs`: förenklade nät, texturer i arrayer, WebP och MP3 så att nedladdningen till telefonen blir runt 18 MB.

## Poly Haven, 3D-modeller (CC0)

Licens: https://polyhaven.com/license

| Modell | Används till |
|---|---|
| [fir_tree_01](https://polyhaven.com/a/fir_tree_01) | Granar (tre varianter) och torrgranar. Stam och grenar förenklade, barren omgjorda till kvistkort med modellens egna kvisttexturer |
| [pine_tree_01](https://polyhaven.com/a/pine_tree_01) | Tallar (tre varianter) |
| [fir_sapling](https://polyhaven.com/a/fir_sapling) | Unga granar |
| [pine_sapling_small](https://polyhaven.com/a/pine_sapling_small) | Unga tallar |
| [dead_tree_trunk](https://polyhaven.com/a/dead_tree_trunk), [dead_tree_trunk_02](https://polyhaven.com/a/dead_tree_trunk_02) | Liggande stockar, även stockarna runt elden. Barken används också till stugans timmer |
| [tree_stump_01](https://polyhaven.com/a/tree_stump_01), [tree_stump_02](https://polyhaven.com/a/tree_stump_02) | Stubbar |
| [rock_moss_set_01](https://polyhaven.com/a/rock_moss_set_01), [rock_moss_set_02](https://polyhaven.com/a/rock_moss_set_02), [boulder_01](https://polyhaven.com/a/boulder_01) | Mossiga stenar och block |
| [dry_branches_medium_01](https://polyhaven.com/a/dry_branches_medium_01) | Nedfallna grenar |
| [pine_roots](https://polyhaven.com/a/pine_roots) | Rötter vid foten av stora träd |
| [fern_02](https://polyhaven.com/a/fern_02) | Ormbunkar (förenklade till två LOD-nivåer) |

## Poly Haven, texturer (CC0)

| Textur | Markskikt |
|---|---|
| [forest_leaves_04](https://polyhaven.com/a/forest_leaves_04) | Barr och förna |
| [forrest_ground_01](https://polyhaven.com/a/forrest_ground_01) | Skogsmark med löv |
| [mossy_rock](https://polyhaven.com/a/mossy_rock) | Berg i dagen, stugans grund |
| [rocky_trail](https://polyhaven.com/a/rocky_trail) | Stigen och stigarna |
| [asphalt_02](https://polyhaven.com/a/asphalt_02) | Landsvägen |
| [rocks_ground_01](https://polyhaven.com/a/rocks_ground_01) | Grusvägrenen |
| [leafy_grass](https://polyhaven.com/a/leafy_grass) | Gräsmark i det öppna |
| [forest_ground_04](https://polyhaven.com/a/forest_ground_04) | Bar jord vid stigkanter |

## ambientCG (CC0)

Licens: https://docs.ambientcg.com/license/

| Material | Används till |
|---|---|
| [Moss002](https://ambientcg.com/view?id=Moss002) | Mossa på marken |
| [Bark009](https://ambientcg.com/view?id=Bark009) | Björkbark (blekt, med målade lenticeller) |
| [LeafSet014](https://ambientcg.com/view?id=LeafSet014) | Björklöv på kvistkort |
| [LeafSet009](https://ambientcg.com/view?id=LeafSet009) | Blåbärsris |

## Kenney (CC0)

Licens: https://creativecommons.org/publicdomain/zero/1.0/

| Paket | Används till |
|---|---|
| [Impact Sounds](https://kenney.nl/assets/impact-sounds) | Steg i skogen (`footstep_grass`), på grus (`footstep_snow`), på asfalt (`footstep_concrete`) |
| [RPG Audio](https://kenney.nl/assets/rpg-audio) | Steg på stigen (`footstep00`–`09`) |

## Gjort här

- Björkarna byggs i `build.py` (stam, grenar och kvistkort) med texturerna ovan.
- Grästuvorna ritas strå för strå i `build.py` (avsmalnande strån, torra strån och vippor) och sätts på korsade kort.
- Stugan, tornet, bilen, stängsel och stolpar byggs i `src/meshbuild.rs`.
- Impostorer bakas i webbläsaren vid start från samma trädmodeller: åtta vyer per träd med färg och normal, så de ljussätts som allt annat, också på natten.
- Vind, eld och bilmotor är syntetiskt brus i `src/audio.rs`.
