# Map data and updates

Everything the app knows about the event lives in the `data/` folder (about 24 MB for all four maps: Archipelago, Volcano Valley, South Eastern City and Northern Islands):

| File | Contents |
|---|---|
| `manifest.json` | Game version, source revisions and a SHA-256 for every file |
| `core.json` | BR brackets, unit ranges and names, vehicle battle ratings, kill-feed wording, mission rules |
| `levels/<map>.json` | Every site and unit position for both side layouts and all BR brackets |
| `levels/<map>.roads.json` | Road network used to route columns |
| `levels/<map>.lines.json` | The same roads for drawing: those on the map picture in its own colour, and those the picture leaves out |
| `levels/<map>.webp`, `.small.webp`, `.height.webp` | Map picture, the same one smaller for phones, and terrain heights |
| `units/*.webp` | Small unit pictures: from the game's files, or where those have none a screenshot from the game or a photograph (`photo_*`) |

## Staying current after game updates

A scheduled job (`.github/workflows/data.yml`) runs every day:

1. reads the newest public datamine;
2. finds every Nuclear Escalation mission by itself - a new map or BR bracket needs no code change;
3. rebuilds the pack with `pipeline/update.py`; map pictures, roads and terrain are fetched again when they changed at their source;
4. runs the engine's battle tests against the new pack;
5. if anything changed, publishes it to the `data-feed` branch.

The app checks that branch when it starts and every 20 minutes (and on demand in Settings). A download is verified file by file against the manifest's checksums and test-loaded, and takes the place of the working data at the next start, so a broken or interrupted update can never leave the app without a map and nothing changes in the middle of a battle. The pack is data only; nothing in it is run as code.

## Sources

- **Read directly from the datamine by this project** (`pipeline/extract.py`, `pipeline/extras.py`): the list of missions and maps, every unit position for both side layouts and all BR brackets, convoy links, rocket-launcher areas, map bounds, mission settings, every vehicle's battle rating, unit names in all game languages, kill-feed wording and nuclear bomb yields.
- **Taken from majorlier's Nuclear Thunder Interactive Map** (data files only): weapon and radar ranges, the mission's rule constants, and terrain, roads and map pictures. The last three exist only in the installed game, not in the datamine.
- **Screenshots and photographs** (`pipeline/photos`): vehicles and ships the game's files have no picture of. `photos.json` holds the author and source page of each; entries with `"game": true` are screenshots from the game, the others photographs of the real vehicle with their licence. The app shows the author under the picture. To replace a photograph, put a 480 pixel wide WebP picture into the folder and change its entry.

So a new map or BR bracket appears with correct positions as soon as it reaches the datamine. A unit type nobody has ranges for yet still shows up, just without a range ring. If the datamine's event files are newer than the reference ranges, the manifest lists them under `pending_game_changes` and Settings says so.

Game version 2.62 changed how missions pick units per BR bracket: a site now names a group, and one shared table (`ecs_templates_rank_tables`) maps each group to templates per rank range. The extractor reads both the old and the new form.

`pipeline/compare.py` checks this project's extraction against the reference one. At game version 2.61.0.17 the two agree on all six missions: 11,468 unit placements, zero differences.

## A map the app has never seen

If you join a battle on a map that is not in the data yet, the app shows the game's own picture of that map with everything the game reports live on top, and suggests checking for a data update.

## Rebuilding by hand

```bash
python pipeline/update.py
```

Add `--assets` to also rebuild map pictures, terrain and roads. Requires Python 3.11+, Git and Pillow.
