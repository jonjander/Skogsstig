"""Download the CC0 source assets into tools/assets/.cache.

Sources are listed in ASSETS.md. Everything here is CC0 (Poly Haven, ambientCG, Kenney).
"""

import json
import os
import subprocess
import sys
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
CACHE = os.path.join(HERE, ".cache")
UA = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130 Safari/537.36"

PH_MODELS = [
    "fir_tree_01",
    "pine_tree_01",
    "fir_sapling",
    "pine_sapling_small",
    "dead_tree_trunk",
    "dead_tree_trunk_02",
    "tree_stump_01",
    "tree_stump_02",
    "rock_moss_set_01",
    "rock_moss_set_02",
    "boulder_01",
    "fern_02",
    "dry_branches_medium_01",
    "pine_roots",
    "grass_medium_01",
]
PH_MODEL_EXTRA = {
    "fern_02": ["Alpha"],
    "fir_tree_01": ["twig_alpha"],
    "pine_tree_01": ["twig_alpha"],
    "grass_medium_01": ["Alpha"],
}
PH_TEXTURES = [
    "forest_leaves_04",
    "forrest_ground_01",
    "mossy_rock",
    "rocky_trail",
    "asphalt_02",
    "rocks_ground_01",
    "leafy_grass",
    "roots",
    "forest_ground_04",
]
ACG = ["Moss002", "LeafSet014", "LeafSet009", "Bark009"]
KENNEY = {
    "impact-sounds": "6173736574732f696d706163742d736f756e6473",
    "rpg-audio": None,
}


def sh(*args, **kw):
    return subprocess.run(list(args), check=True, **kw)


def curl(url, path, ua=False):
    if os.path.exists(path) and os.path.getsize(path) > 0:
        return
    os.makedirs(os.path.dirname(path), exist_ok=True)
    cmd = ["curl", "-sfL", "-o", path, url]
    if ua:
        cmd[1:1] = ["-A", UA]
    sh(*cmd)


def ph_json(name):
    out = subprocess.run(["curl", "-s", f"https://api.polyhaven.com/files/{name}"], capture_output=True, check=True)
    return json.loads(out.stdout)


def ph_model(name):
    info = ph_json(name)
    base = os.path.join(CACHE, "ph", name)
    g = info["gltf"]["1k"]["gltf"]
    curl(g["url"], os.path.join(base, f"{name}.gltf"))
    for rel, v in g["include"].items():
        curl(v["url"], os.path.join(base, rel))
    for key in PH_MODEL_EXTRA.get(name, []):
        entry = info[key]["1k"]
        ext = "png" if "png" in entry else "jpg"
        curl(entry[ext]["url"], os.path.join(base, "textures", f"{name}_{key.lower()}_1k.{ext}"))


def ph_texture(name):
    info = ph_json(name)
    base = os.path.join(CACHE, "ph", name)
    for key, fname in [("Diffuse", "diff"), ("nor_gl", "nor"), ("Displacement", "disp")]:
        if key not in info:
            continue
        curl(info[key]["1k"]["jpg"]["url"], os.path.join(base, f"{name}_{fname}_1k.jpg"))


def acg(asset):
    base = os.path.join(CACHE, "acg", asset)
    zp = base + ".zip"
    curl(f"https://ambientcg.com/get?file={asset}_1K-JPG.zip", zp)
    with zipfile.ZipFile(zp) as z:
        z.extractall(base)


def kenney(slug, did):
    base = os.path.join(CACHE, "kenney", slug)
    if os.path.isdir(base):
        return
    jar = os.path.join(CACHE, "kenney.cookies")
    page = subprocess.run(["curl", "-s", "-A", UA, "-b", jar, "-c", jar, f"https://kenney.nl/assets/{slug}"],
                          capture_output=True, check=True).stdout.decode()
    if did is None:
        did = page.split("data-download-id='")[1].split("'")[0]
    link = subprocess.run(["curl", "-s", "-A", UA, "-b", jar, "-c", jar, "-H", f"Referer: https://kenney.nl/assets/{slug}",
                           f"https://kenney.nl/download-link/{did}"], capture_output=True, check=True).stdout
    url = json.loads(link)["url"]
    zp = base + ".zip"
    os.makedirs(os.path.dirname(zp), exist_ok=True)
    sh("curl", "-sL", "-A", UA, "-b", jar, "-o", zp, url)
    with zipfile.ZipFile(zp) as z:
        z.extractall(base)


def main():
    os.makedirs(CACHE, exist_ok=True)
    for m in PH_MODELS:
        print("model", m, flush=True)
        ph_model(m)
    for t in PH_TEXTURES:
        print("texture", t, flush=True)
        ph_texture(t)
    for a in ACG:
        print("ambientcg", a, flush=True)
        acg(a)
    for slug, did in KENNEY.items():
        print("kenney", slug, flush=True)
        kenney(slug, did)


if __name__ == "__main__":
    sys.exit(main())
