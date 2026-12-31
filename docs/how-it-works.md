# How it works

## Reading the game

While War Thunder runs it serves a small read-only web page on your own computer (`http://127.0.0.1:8111`). The app asks it a few questions several times a second:

| Page | What the app takes from it |
|---|---|
| `/map_obj.json` | Every icon on your tactical map: position, colour, type |
| `/map_info.json` | Map size and grid |
| `/indicators` | Which vehicle you are in |
| `/state` | Altitude and speed |
| `/hudmsg` | The kill feed and the battle clock |
| `/mission.json` | Whether the battle is running |

Nothing else is read, and nothing is ever written to the game.

## Recognising the battle

- **Map** - runway positions are compared with every map in the data.
- **Colours** - usually friends are blue and enemies red, but you can have set any colours you like. So the app first sorts the icons by colour and then tries both ways to read them. Yours is the side that is on the map completely (the enemy is there only where somebody sees them), whose airfield you stand on, and whose nation your aircraft belongs to. Once it has proved itself in a battle, the app remembers it for the next one.
- **Side** - airfields painted in the friendly colour show which half of the map is yours.
- **Layout and BR bracket** - each BR bracket fields different air-defence systems and the two factions arrange theirs differently. Your own side's ground units are always on the map, so their pattern is a fingerprint that settles within seconds. A layout that expects friendly units where none has ever appeared loses points. Only what is reported at exactly the same place again and again counts, so passing columns do not disturb it, and an answer that has been certain is only given up for a clearly better one.
- **Tie-breakers** - unit names from the kill feed, and your own vehicle's battle rating (a battle cannot be in a bracket below it).

Every answer carries a confidence, and you can override any of them.

### One battle or the next?

The game's page is not a steady source. In the middle of a battle it can answer with an empty map, say "no map", or count its map number up when you change aircraft. So none of these ends a battle for the app. It starts over only when the map's size changes, when the game was restarted (its messages are numbered from 1 again), or when the battle clock in the kill feed jumps back.

After more than 20 seconds without a map the app begins afresh, but keeps the last battle aside. If the kill feed's clock then simply went on, it is still the same battle, and everything known about it comes back. The kill feed also holds messages from before the app was started; they are used as soon as a new one shows that they belong to this battle.

The app also writes down what it knows every ten seconds. If it is closed in the middle of a battle, by an update or by mistake, it picks the battle up again: the last kill-feed line it had read has to be there again, word for word, or the notes are not used.

## Destroyed or just out of sight?

The mission only shows an enemy unit while a friendly unit or radar detects it, and for ten seconds after. So a unit leaving the map proves nothing by itself. Two things tell the app that something was destroyed: the kill feed, and a gap on the map.

**The kill feed** names the type of what was destroyed and who did it, never where. The app treats every line like a case with suspects. All units of that type are kept, and everything it knows makes each of them more or less likely:

- A unit seen on the map after the line was written was not meant.
- One of that type left the map at that very moment, while its neighbours stayed.
- One of that type has been missing since then, although everything around it is on the map.
- It was your kill, and that one stands where your point of interest had been resting. The app learns which name in the feed is yours: it writes the aircraft you fly, and what it destroys is where you had been aiming.
- What one player destroys within a minute or so stands close together. A bomb or a salvo hits one place, not five.
- Every line needs a unit of its own. With three lines and three places left, it was all three.

As soon as one unit is likely enough, the line is laid at it: *confirmed* or *probable*. When that unit shows up again after all, the line goes back to the open ones and to the next best place, so a wrong guess repairs itself. Until a line is settled, its places are marked "?" on the map and the log says how likely the first one is.

**A gap on the map** counts without any line: a unit that left the map while its neighbours stayed visible for longer than detection lingers, or one that is missing for longer than the app has learned that a living unit needs to appear. This needs no earlier sighting, so it also finds targets destroyed before you joined. Your own side's ground units are always on the map, so there a missing unit is a dead one almost at once.

And whatever you mark yourself counts more than any of this.

What cannot be known stays open: an enemy unit in an area nobody has looked at since you joined is shown as it was at the start of the mission.

### Depot buildings

Fuel tanks, ammo stores and tank garages are ordinary mission units with a name in the kill feed and an icon on the map, so the app tracks them in the same way. A depot counts as destroyed when its main building is. The mission repairs it 900 seconds later, and only then (or when the depot is captured) do its air-defence units come back. When nobody saw a building being destroyed, nobody knows when it will be back either: the app then takes back its call five minutes after it last found the building missing.

A unit that shows up again is alive again, whatever was decided before. Units the mission restores on a timer show when they may be back.

Icons on the game's map are matched to mission units one to one, nearest first. The game sometimes draws every icon shifted by the same few dozen metres; the app measures that shift from all matched icons and takes it off before matching, so a kill is put on the right unit even then.

## Ships

Warships sail closed patrol routes from the mission. A ship on your map is followed and its real speed measured. When it drops off, it keeps moving along its route at that speed (dashed ring). A ship never seen is placed from the battle clock. A ship that vanishes while nearby units stay visible, or that the kill feed names, is marked sunk.

## Captured sites

Depots, strongpoints, assembly areas and airfields can be taken by AI columns. When icons of the other side sit on a site's unit positions for a few seconds, the site changes hands: its colour, the alerts and the strike targets follow the new owner. Capture zones and runways on the game's map wear the colour of their owner, so sites taken before you joined are right as well. You can set the owner by hand in the site's details.

## Columns

The event's own rules, read from the game script, make columns predictable:

- they drive along the level's roads at a fixed speed and go straight for the last stretch;
- a fuel or ammo depot sends a column whenever its stock reaches a threshold, which works out to one every six minutes;
- supply columns go to one of the three nearest friendly storages; armoured columns pick one of the three nearest targets.

While a column is on your map the app follows it and works out which route it is on. When it drops off, the app keeps moving it along that road at the speed it was doing; the amber band shows the uncertainty, which grows the longer it stays unseen. Once one column from a depot has been seen, that depot's rhythm is known and its next departures are listed.

## Strike alerts

Every update the app counts live enemy units inside your chosen blast radius around each enemy site and each column. When a column is inside that radius of a depot or strongpoint, or will be within the warning time you set, the area glows softly on the map and on the mini map, and a quiet tone plays (optional). Friendly units inside the radius are counted and shown as a warning.

## Target guide

Your point of interest is one of the icons on the game's map. The app compares it with the mission position of every enemy unit and building that is still standing and shows the way to the nearest one in metres, east-west and north-south, as on the game's map. When you have clicked a site, it goes through that one: the radar that guides the missiles, other radars, launchers, the rest. A target the point has rested on counts as dealt with, so the next one is suggested without waiting for the hit. The shift of the icons described above is taken off first. The guide is only in the main window, not in the mini map.

## Other screens

The engine does not care who looks at it. The app's window, a tab in your browser and a phone all show the same battle.

- **A phone** gets it from a small web server in the app that only runs when you have switched it on. A full picture of the battle is over a hundred kilobytes, three times a second, so the phone gets it in sections of plain numbers and only those that changed: a few kilobytes. The page itself is about 70 kilobytes, loads a smaller map picture, lets the graphics chip move it and draws again only when something is new.
- **The browser version** is the same engine compiled to WebAssembly, running inside the page. The game's page allows any website to read it, and the browser asks you first.
- **Earlier battles** are kept in the same small sections, one or two megabytes for a whole battle.

## When the window fails

The window is only a view. The battle is followed by the engine, which runs in the app itself, while the window is drawn by Microsoft WebView2 in processes of its own. Next to a game that takes all the memory it can get, one of those processes sometimes ends, and the window would stay black or white. The app watches them:

| What happened | What the app does |
|---|---|
| The graphics process ended, or the driver was restarted | draws the map and its symbols again; when it keeps happening, with a lighter map picture |
| The page crashed | loads it again |
| The whole browser behind the window ended | opens the window again in the same place, behind the game if it was behind it |
| The page has not answered for a while | loads it again, then opens a new window |
| Nothing of this helps | starts itself again, once |

None of it takes the focus away from the game. What failed is kept in `problems.log` in the app's data folder and is part of a problem report.

On Linux the window is drawn by WebKitGTK, and some graphics drivers get a white window or a crash out of it. When a start comes to nothing, the next one takes a safer way by itself: without the fast path to the graphics card, then without composition, then drawn by the processor, and in the end in a tab of your own browser.

## What it cannot do

- Place aiming points for you. The game accepts them only from clicks on its own tactical map, and a program that clicks for you would break its rules.
- Run on a console. PlayStation and Xbox do not offer the page the app reads.
- See your aiming points. The game's page has not been seen to report them, only the point of interest.
- See units that nobody on your team detects.
- Know the blast radius of each bomb (not in the game files) - you set it.
- Tell whether Gaijin will keep the local web page as it is.
