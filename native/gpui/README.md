# Borrowed Sleep

Enter a dream, investigate a secret and bring the evidence back. In the first story, **After the Vows**, walk into a wedding and find out who Mira plans to leave with before the last car goes. The answer changes with the seed.

**First play.** Press Enter on the invitation, walk up to Mira and press E. Ask her to walk somewhere private, or find the valet and ask about the luggage. You can send someone to investigate on your behalf. Tab opens a separate conversation with the Architect. Try “start the first dance” and watch who leaves the room.

The clock waits on the invitation. Choose a story with the mouse, ← → or 1–4. **P** opens **Agents**, where you pick the models that play the Architect and the guests. Start with Enter, a click or movement.

| Story | What you’re after |
| --- | --- |
| 1 · After the Vows | Identify Mira’s companion. |
| 2 · The Glass Negative | Find who took a family photograph. |
| 3 · Dead Air | Trace a hidden broadcast. |
| 4 or F · In the Frame | Change what Mira wants out of the wedding portrait. |

See [playtest notes](PLAYTEST.md) for experiments, measured results and limits.

## Playing

| Control | Action |
| --- | --- |
| Click, mouse | Capture and look around. Arrow keys also work. |
| WASD, Shift, Space | Walk, sprint, jump. |
| Hold C | Duck for a closer look at a table or to drop out of sight behind cover. You can move slowly and use a tool. |
| Q | In the hotel, aim at a loose object within 2.35 m to pick it up. Q drops it again. Outside, use the nearby lift or waterwheel. |
| X, V | V or a captured left click throws what you are carrying. X stows or draws a tool. V or a captured left click uses your item. Hold either trigger for automatic fire. |
| E | Talk to a named guest or inspect the object you face. Aim down to inspect near someone. |
| Tab | Change the world privately. |
| Enter, Escape | Send or cancel. The text field accepts paste and system text input. |
| N | Pause for evidence. Use ← → to review conversations. In an extraction, choose 1–4 and Enter to answer, or click. |
| F, R | In the later stories, face a nearby guest and press F to enter their dream. R wakes you one layer. |
| M | Mute or unmute the game. |
| G, F3 | Open Graphics on the invitation, during play or while paused. The game clock stops until you return. |
| Escape | Pause or resume. While paused, use ↑ ↓ and Enter or the mouse. R leaves for another extraction, F for In the Frame. |
| Enter after an ending | Continue with a fresh seed. |

The line under the clock says how **the subconscious** feels about you. Its meter fills as the crowd notices changes, and pursuit starts at the tick. Red closes in from the edges as it turns suspicious, angry and then hunts you. A reading beneath it, such as Mira’s, belongs to the person in this layer. Someone can trust you while the room turns on you. The first three stories can all be solved without violence.

Watch nearby guests at 35%. From 55% someone may step into your path and raise a hand. Back off or undo the edit with Z. Walking into them can earn a shove. Forcing your way through again can start a hunt, as can raising pressure to 75%. Hunters try to cut off your retreat. Dodge during the windup, put a wall between you and the crowd and stay out of sight for five dream seconds. Three hits wake you up. A spectacular change in a crowded room can skip the warning.

### Inside another dream

**The Glass Negative** and **Dead Air** let you investigate at the hotel, dive into a guest’s dream or do both. Walk towards a named guest until you see **F   Enter dream**. Inside, press **E** at the floating object to recover a clue. **N** opens your notes and shows the path back. Stand near another guest to go deeper with **F**. Return with **R** at any time and answer at the hotel.

Each guest has a world of their own, complete with a cast and a keepsake. Compare what you find in two first-layer dreams, or follow a single path for more direct evidence. The air, time, changed scenery and people you leave behind stay where you left them. Coming back to the same person resumes their clock. A timeout or a successful attack that wakes you costs the current layer. Your notes survive.

On the invitation, press **C** or click the sedative to cycle through earned doses. Every run starts with Light selected. You can change it until you start the mission. The hotel does not count towards the layer limit.

| Dose | How to earn it | Guest layers | Time per guest in extraction |
| --- | --- | --- | --- |
| Light | Available from the start | 1 | 60 seconds |
| Sustained | Solve 2 different missions and return with keepsakes from 2 different dreamers | 2 | 90 seconds |
| Deep | Solve 3 different missions and return with keepsakes from 4 different dreamers at depth 2 | 3 | 120 seconds |

For training credit, examine a keepsake, wake voluntarily all the way back to the hotel and win the mission. A forced wake costs the current trip’s credit. You keep your notes and previous successful trips. With Light, visit Mira, wake, then visit Ada from the hotel. With Sustained, enter Ada from Mira’s world for a depth-two clue. Replays can train you on new dreamers even though the mission counts once. Your best recovery depth for each guest and completed stories are stored in `Mastery.json` beside graphics preferences.

Try a different visual treatment through the Architect. Use “print this room as a cyanotype” or the direct rule `js:lens({style:"cyanotype"})`. The other looks are `afterglow`, `stained_glass`, `ink`, `gouache`, `noir`, `gilded`, `neon`, `sodium` and `natural`. “Anamorphic lens” changes only the glass, and “the Batman” adds the dark amber `sodium` print, which Ada’s archive has from the start. The change stays in this world. Use `js:lens("reset")` for its original look, or Z to undo.

**In the Frame** requires Sustained or Deep. This planting mission uses a fixed route with its own clocks. It begins in the same hotel. Stand near Mira, face her and press F. Look for Ada by the platform camera. Enter her dream the same way. The station clock is suspended while you’re in the archive. R brings you back one step. Each world retains its cast, props, timing and physics.

<details>
<summary>Clues for a second playthrough</summary>

- For an extraction, compare physical clues, interview the witness or follow someone during the performance. “Check the luggage in the garage and report back” sends a guest on a real trip. “Open the garage” can shorten the trip. Darkness, blocked routes and other instructions matter.
- Give a confidant a reason to talk. Introduce yourself, ask to speak privately and lead them beyond the other guests’ hearing. Ask about the subject of the mystery.
- In the archive, compare two prints, use the safelight to develop a negative, talk to Ada or watch her open the drawer. Back at the station, try a timer, a mirror or the porter. Let the shutter fire, then wake and watch what Mira does. The two prints come from those actual moments.
- On the platform, “hold the train” stops the countdown. “Release the train in ninety seconds” starts a new one. “Delay the train by 30 seconds” extends a running one.

</details>

## Graphics

Press **G** or select **Graphics** on the invitation or pause screen. Try **2 · Balanced** if the camera feels choppy. **1 · Performance** favours speed, **3 · High** is the default and **4 · Ultra** raises the pixel budget and finish for high-DPI displays. Escape returns to where you were, including a paused game. Use the mouse or ↑ ↓ to choose a setting and ← → to adjust it. The app remembers changes on this computer.

| Preset | Scale (cap native / portable) | Reflections & lens | Shadows & finish | Fluid drops |
| --- | --- | --- | --- | --- |
| 1 · Performance | 60% (3.2 / 1.3 MP) | No floor pass; 1/4 mirrors & water; baked light | 1/4 shadow atlas; half-res AO | 28,000 |
| 2 · Balanced | 75% (3.2 / 1.3 MP) | 1/3 floor, mirrors & water; baked light | 1/2 shadow atlas; half-res AO | 52,000 |
| 3 · High | 100% (3.2 / 1.3 MP) | 1/2 floor, mirrors & water; ray-traced light & polish; auto lens | Full shadow atlas; half-res AO | 96,000 |
| 4 · Ultra | 100% (3.0 / 2.4 MP) | Same + 5-mip floor gather, 9-subframe photo bokeh | 2× shadow atlas; full-res 8+8 AO, 16× anisotropy, clearcoat, AgX curve, halation, RCAS | 160,000 |

- **Render scale** changes the width and height of the 3D view (50–100%). Text stays at the window's resolution.
- **Temporal anti-aliasing** shifts the live camera across a 16-sample sub-pixel cycle and reprojects the previous frame with motion vectors for people and depth for rooms. Additive sparkles, water and HUD draw after settle. Cuts and photographs discard history.
- **Ray-traced light and reflections** run on **High** and **Ultra** reflections when the GPU supports hardware ray queries and the view is straight (not folded, mezzanine or a photograph): a half-resolution pass traces direct lamp/fire shadows and room bounce into first-order harmonics, smoothed temporally and spatially, and a full-resolution pass traces polished-surface reflections with temporal reprojection across frames. On lower settings, bent views or unsupported adapters, the renderer falls back to the baked 3D lamp/bounce volume and screen-space contact occlusion.
- **Exposure, white balance and automatic lens** read a centre-weighted log average of the scene each frame, adapting smoothly between warm lamplight and dusk sky while ignoring saturated surfaces. On **High** and **Ultra** reflections, the same meter tracks distance at the centre of the frame for a shallow close-up depth of field that relaxes while running.
- **Fluid** (`liftWater()`, `waterFigure('Mira')`, `releaseWater()`, or phrases like “lift the water” and “make the water remember Mira”) runs a GPU particle-and-grid simulation with wet floor puddles, ripples, refraction and a room reflection probe. The water comes from the garden fountain, from glasses on the tables, or from the rain under an open sky. Its buffers allocate on first use, release when dry, and are skipped if the GPU lacks the required compute storage limits.
- **Reflections**, **shadows**, **camera motion** (`Full` or `Reduced` level camera), the **finish** (`Dream` or `Raw`: the prismatic light show, painted skies, bloom, starbursts and split colours over the plain picture, and each dream’s own print; stronger in deeper dreams and while the Architect rewrites the room; `--raw` for stills and sequences), the **lens** (`Spherical` or `Anamorphic`: detuned 2x cinema glass over either finish, with a sharp middle, soft curved sides, tall oval lights with split colours and horizontal flares, and no change of grade; `--anamorphic` for stills, sequences and benchmarks) and **frame rate** (3D resolution and recent frame intervals, including 95th percentile submission times) can be set separately.

## Putting something in your hand

In Tab, try “give me a lantern” or “make a pocket orrery that toggles snow and slow motion when I click.” A lantern lights the room. The hammer can knock a candelabrum over or break a created prop. An extinguisher can douse a guest or treat a patch of fabric. A pistol or hammer can kill a guest and draw the crowd's attention. Click once to capture the mouse, then click again to use the item. **V** works without mouse capture.

Try “give me a two-handed automatic rifle with a wooden stock” or “make a brass launcher whose shots break the wall.” The Architect writes geometry and trigger behavior. Automatic fire uses the dream clock. A launcher can fire a projectile that travels through the room before the effect runs. Both have to clear cover at the muzzle. Aim at the plaster beside a door to cut another way through.

### Make a throw or start a chain reaction

Try *Put a heavy blue glass ball in my hand and stand six wooden pins in a triangle down the aisle*. A loose object stays in the simulation as you carry it. It can bump into the door on the way through. Aim down with **C** held and press **Q** to retrieve a ball from the floor. Picking up a body stows a drawn tool automatically.

To try the throw directly, paste this line into Tab.

```js
js: holdHere("Pearl", oval("glass#2266BB",[0,.12,0],[.24,.24,.24]), {mass:3,collider:"sphere"})
```

For a set, `buildGroup` keeps the offsets in metres and turns the whole layout together. Try this in a clear aisle.

```js
js: const tiles=buildGroup(Array.from({length:8},(_,i)=>({
  name:"Fin "+i, parts:[box("wood",[0,.12,0],[.075,.24,.028],.003)],
  at:[(i-3.5)*.12,0], yaw:90, loose:true
})),{yaw:90})
tipToward(tiles[0],tiles[1])
```

Only the first tile gets a push. The rest fall through contact. Set `loose` to an object with mass, friction, restitution, spin or velocity for individual pieces. For a single prop use `loose(p,options)`. Each loose design must fit within 80 cm on each axis, 24 parts and 8,000 triangles. Use a sphere for balls and the default convex hull for other shapes. The layer can accommodate up to 12 small designs or four heavy ones, subject to the combined geometry limits.

### Program a tool

The live Architect can write a shape and a new click action in one JavaScript rule. This is a compact version of an orrery it made in a playtest. Paste the whole block into Tab, including `js:`, to run this version directly.

```js
js: wield("Pocket orrery", [
  spindle([0,0,0], [0,.14,0], [["wood",0,1,.025],["brass",.85,1,.03]]),
  rod("brass", [[0,.14,0],[0,.20,0]], .005),
  oval("light#FFD878", [0,.25,0], [.065,.065,.065]),
  ...[90,55,25].map((tilt,i) =>
    hoop("brass", [0,.25,0], .095 + .025*i, .003, [tilt,i*30,0])),
  oval("glass#467FE0", [.095,.25,0], [.022,.022,.022]),
  oval("roseglass", [0,.318,.098], [.026,.026,.026]),
  oval("amber", [-.13,.25,.064], [.019,.019,.019])
], "const snow = hit.uses % 2 === 0; w.snow = snow ? 1 : 0; timeScale(snow ? 1/3 : 1)")
```

Each click runs the function body in a fresh, bounded JavaScript context. It sees the current `dream.time`, `dream.guests`, `player` and `hit`. Use `hit.who` for a visible person, `hit.contact` to distinguish a surface from empty air, and `hit.uses` for the number of prior clicks. Use `guest("the groom")` to read Julian's current position and condition, `igniteGuest("Julian")` for his clothes, and `ignite(x,z,y)` for a fixed spot. When a request points at something, `ahead(3)` uses the view from submission. Every click takes a new aim.

For a newly invented firearm, pass `firearm({rate:9,impulse:.78})` as the third argument of `wield`, alongside a fourth argument like `{length:.9,grip:[0,-.08,.15],muzzle:[0,0,-.5]}`. Supply contact points in original design units, with +Y up and −Z forward. Rate 0 is single fire. A positive rate sets shots per dream second. Recoil, flashes, casing movement and the shot are handled together. For a projectile instead, use a click body such as `launch({speed:22,gravity:0,trail:'jet'},'blast(hit,3)')`. The impact body gets the new contact. It can also ignite a moving surface with `igniteSurface(hit)`.

For a striking tool pass `swing("sweep",.7)` as the third argument to `wield`. Other strokes are `"chop"` and `"thrust"`. Build the shaft down −Z and set the muzzle at the striking head. Aim at the bowl of a glass to tip it, then try a harder blow. Contact is measured at the instant of the strike. Hold **C** to reach the floor with a short tool.

For a working light add `beam:true` in the fourth argument to `wield`, or give it `beam:{color:0xffda98,range:8,angle:6,power:1}`. Range starts at the emitter. The light stays on while the tool is drawn. The click callback can use `hit` to act on the illuminated target. Stow the tool to put out the light.

An action runs later in its own world snapshot. It can use the current scene and its arguments. Embed any construction-time constants in the action string. The Architect tries representative contacts before delivering the tool, including nested impacts. A successful trial can still miss paths that need a particular target, count or scene state.

Rules can use loops, functions, arithmetic and the game's scene operations. The engine checks the geometry, occupancy, people and active layer. Rule source is limited to 12 KiB, a handheld design to 24 KiB of serialized geometry instructions, and its click body to 2400 UTF-8 bytes. The script has no filesystem or network APIs. A new engine capability still requires native support.

### Draw a handgrip

The game takes cross-sections through a handheld design and fits the glove around a straight stem at either end. Leave about 10 cm of clear handle, 2–5 cm across, after fitting. If the design has no handle, the hand holds it on a small socket. For a tall upright instrument, draw the shaft along +Y, leave room to grasp it about 24 cm below the top, and specify only its length. This one changes the pace of the room.

```js
js: wield("Storm glass", [
  spindle([0,-.37,0],[0,.27,0],[["wood",0,1,.015],["brass",.91,.98,.018]]),
  oval("prism",[0,.3,0],[.1,.1,.1])
], "timeScale(w.timeScale === .5 ? 1 : .5)", {length:.72})
```

### Look through a lens

Ask for binoculars or a table telescope. Click or press V to use a handheld instrument. E operates a control in reach, otherwise it lowers the lens. Esc always lowers it during play. Stowing the held tool with X lowers it too.

Bind `magnify(player.zoom > 1 ? 1 : 4)` to a tool or control for a four-power toggle. The live view narrows from the same eye position, so walls still block the view. Use `magnify(4, "the groom")` indoors to frame a guest once, or supply a point `[x, y, z]`. Look around to take over. If you leave the view alone, lowering it turns back to the original angle. Aim by hand outdoors. Power ranges from 1 to 8 and the lens responds in real time even when the dream is slowed.

### Give a prop a job

A rule can build a switch, connect it to a moving object, and make each
press change what the player can walk through. Try this in a clear aisle.

```js
const p=craft("Switch",0,3.3,[
  box("wood",[0,.55,0],[.22,1.1,.23]),
  box("brass",[0,1.2,0],[.38,.24,.28])
])
animate("Screen",[box("metal",[0,1,0],[2,2,.12])],
  [[1.6,0,2.4],[1.6,2.5,2.4]],{speed:0,ground:false,face:false,solid:true})
interact(p,{label:"Lift",onUse:
  "self.state^=1;self.label=self.state?'Lower':'Lift';retime('Screen',self.state?1.8:-1.8)"})
```

Aim at the switch and press **E**. The moving screen carries its collider.
An `onHit` rule can also respond to a projectile. Each prop owns its own
integer `self.state` (0–65535) and prompt `self.label`. Handlers run in a
fresh sandbox, so use `self` and `hit` inside them, never captured variables.
To push things from a tool action, call `impulse(hit,2.7,1.2)`. Negative force
pulls toward the tool. Whether a chair tilts or slides depends on the impact.

To attach a real light to a prop, call `spotlight(p,{from:[0,1,0],to:[0,0,3],mounted:true})`. The offsets turn with the prop. Use `interact(p,{label:"Switch lamp",onUse:"self.light()"})` for a switch. A guest name or an XYZ anchor also works as a spotlight target. The room can have two active spotlights plus the hand beam.

### Draw someone’s attention

An invented tool or switch can make a real sound. For example, make a bell ring at a point in the room. You can also put this call inside the action of a held object.

```js
sound("bell", {at: [3, 1, -2], range: 8, pitch: 1, volume: .8})
```

Choose bell, knock, clatter, rattle, shutter, click, glass, metal, ceramic, step, scuff, strike, whoosh or hiss. Omit the position to play from your location. A guest who hears it can glance at the source. One wall muffles the cue, and two separate barriers block it. Each edit may play up to four sounds.

### Stop one person's clock

Try *Give me a flashlight that freezes the person I shine it on. Another
click thaws them.* While the rest of the room moves, a stopped guest keeps
their pose, can block a route, and cannot talk, pursue or complete an event.
A second click on that person lets them move again. A freezing action is
conspicuous to witnesses. Z can undo it.

The rule `stasis("Mira",true)` stops one clock. Passing `false` restarts it.
In an on-use or projectile callback, `if(hit.who)stasis(hit)` toggles the
person actually hit. A role or a `guest(...)` reference works too.

### Build a lift in the room

Try *Build me a brass colonnade with a stage I can ride up and back down*.
Terra can combine a stationary frame, a moving platform and a button.
This shorter version uses the frame itself as the button. Step inside,
press **E** and press again mid-stroke to reverse. While riding, you can
look across the room. A person or control directly under the reticle
still takes priority over the platform.

```js
const p=buildHere("Stage",[-1.15,1.15].flatMap(x=>[-1,0,1].map(z=>
  drum("brass",[[.13,0],[.11,.08],[.085,.12],[.085,2.35],[.14,2.42]],[x,0,z])
)))
walkIn(p,[0,0],1.1)
animate("Lift",[
  joint([box("wood",[0,.09,0],[1.95,.18,1.85]),
         box("brass",[0,.19,0],[.5,.025,.5])],
        {pivot:[0,0,0],slide:[0,1,0],solid:true})
],[p.x,0,p.z],{mount:p,pose:0,solid:true})
interact(p,{label:"Raise stage",onUse:
  "self.state^=1;self.label=self.state?'Lower stage':'Raise stage';servo('Lift',self.state,.9)"})
```

`buildHere` measures the assembly, including solid moving parts, and fits
it near the player. Its local front faces +Z. `walkIn(p,[x,z],top)` requests
a clear way in and room to stand at the highest foot level. Use `craft`
for a fixed location. One rule can request four independent
placements. A group of pieces takes one placement.

Use `socket(pivot,parts,{axis,swing})` for a hinge with parts drawn relative
to the pivot. Use `during:[0,.45]` on a lid and `during:[.45,1]` on the
mechanism beneath it to open the lid first. The same timing closes them
in reverse. `around(n,pivot,axis,parts)` makes radial copies on any axis.

For a continuous articulated run, use `chain(points,(to,i)=>parts,{axis:[0,1,0],fold:80,solid:true})` inside `animate`. Give it the successive hinge points at rest. Draw each panel from its hinge at the local origin to the vector `to`. A servo folds alternate panels in opposite directions and their pivots travel together. See the [working screen](src/transit/linkage/folding.js).

### Put an object on a table

`buildHere("Vase",parts,{on:"table"})` looks for room between the existing
place settings. Use a specific fixture such as `"table.2"`, `"aim"` for the
surface you pointed at, `true` for a nearby flat support, or an earlier
`buildHere` prop for a custom plinth. Draw the feet at local y=0 and mount
moving parts at `[p.x,0,p.z]`. The base and its moving parts follow the
support when you move or turn it. Moving the item off the table or removing
its support puts it on the floor. One stable support per item is allowed.
A queued request measures room on the surface when the cue fires.

## A trip to the mountains

Press Tab twice to browse the Dream Book, or press Tab and type *Take me to the mountains*. Offline play also recognizes the request in all three layers. Walk along the bank, try *Raise mountains*, *Make rolling hills* or *Flatten hills*, and press E to return. The outdoor edit stays with the current layer.

For a custom range use `mountains({seed:41,spacing:80,ruggedness:.7,bearing:52})` to set the natural relief. Try `ridge("Pass",[[-70,-56],[-20,-77],[47,-72]],25,14,42)` to draw a crest. Negative rise carves a valley. Move it with `moveRidge("Pass",3,-9)` or remove it with `removeRidge("Pass")`. Edits apply to walking, crossings, vegetation, water, lighting and reflections. The outer terrain extends the view beyond the walking boundary.

## Change the pace

Try **“slow time to 20%”** in Tab, then **“normal speed”** to restore it. “Half speed”, “double speed” and “time scale 0.25” work offline. The multiplier appears beside the clock whenever this layer runs at a different speed. Each dream keeps its own rate on waking or returning.

Walk, jump, listen to the room or watch a falling gift. Everyone and everything in the scene follows the same clock, including the train, mission deadline and queued timers. At 20% speed, **“in 2 seconds, normal speed”** restores the clock after ten seconds of active play. Escape and Notes pause both clocks. Looking around, reading feedback and waiting for the Architect still use real time.

Gravity is independent. Try **“half speed and gravity 25%”**, or `js: timeScale(.5); w.gravity=.25`. The rate `w.timeScale` accepts 0.05 through 3, with 1 for normal speed. Undo restores the edited settings and leaves elapsed time alone.

## Queue a change

Press **Tab**, ask for a change and keep moving. Under the clock, a folding diamond shows what the Architect is shaping or trying again. Timers count down in game time. A cue tells you what the change is waiting for. A brief shimmer marks confirmed locations. If a single change lands out of view, turn toward the distance hint. The result says which parts worked and which fell through.

Reopen **Tab** and click **Cancel** beside a change to stop it, even while it’s being prepared. You can queue up to eight scheduled changes per layer. `cancel 1` and `cancel last` target those numbered orders. `clear queue` clears scheduled changes and requests still in line. Use the row’s **Cancel** button for an immediate request already in progress.

| Try saying | What happens |
| --- | --- |
| “After the photo, tear Mira’s hem slightly” | The original group photo finishes, then the hem snags. “Mend Mira’s dress” repairs it. |
| “As they prepare to dance, set the carpet on fire” | The fire starts while the couple gather. A change that misses preparation expires when the dance starts. |
| “When the dance starts, make it snow” | Snow starts when the couple begin their first turn. |
| “Lights out in ten seconds” | The current dream counts down ten seconds of play. |
| “Queue the toast” | The toast waits for the current performance to finish. If the floor is free, it goes next. |

These cues follow the wedding toast, group photograph, first dance and last cars. In the station, the camera countdown and shutter are the photo cues. A hold delays a finish. Calling off the event drops changes that still depend on it. Pausing or going into another layer freezes the queue. Timers, start cues and finish cues can run late if the live Architect is still working. Preparation cues only run while the cast is gathering. World rules are checked again when they fire.

The [queue](src/queue.rs) also accepts script bodies through `onAssemble("dance", "ignite(0,0,0)")`, `after("portrait", "hem(true)")`, `onStart("dance", "w.snow=1")` and `inSeconds(10, "w.dark=true")`. Event names and spoken aliases come from [the schedule](../wedding/situations.json). Timing a supported action does not add a new action to the engine.

## Models and local play

By default Codex Terra handles both the Architect and the named characters in separate sessions. The game asks for priority on Codex. P also offers Luna for both roles or just the Architect, standard Sonnet via Claude Code, or offline play. Live turns use your installed, signed-in CLI and Python 3. They may use the provider’s network and quota. No microphone is recorded by the game. The operating system can supply dictated text to the focused field.

Each role gets its own tools, instructions, observations and conversation. Model calls run off the simulation thread. A response can change the world only through a validated action in the right visit. Recent private dialogue survives an idle reconnection. The unvoiced guests use local routines and pathfinding. If a session fails the game can continue with local dialogue and commands. The pause screen shows the current mode.

In live play, every typed dream goes to the selected Architect, including familiar requests and timed orders. If the provider is unavailable, the game labels any local fallback. Queue controls, Undo, Redo, Dream Book selections and explicit `js:` rules run in the game.

Local examples include “first dance”, “group photo”, “make a peephole in the garage wall”, “make it snow”, “gravity 20%”, “tip a candle”, “extinguish”, “restore the candles” and “summon a dragon”. Try “follow me” or “meet me in the garden” with a guest. Free-form new objects use the live Architect’s shape vocabulary. For a single new freestanding object, the Architect can shift placement up to 1.8 metres to leave someone room to walk. Use “exactly” or an explicit script to keep an anchor fixed.

## Build and run

On an Apple silicon Mac, open **Borrowed Sleep.app** in the Games folder to play the installed copy. The developer build below creates a separate local bundle. The current game uses Rust, GPUI, wgpu and Blood. No Swift build is needed.

Run from this directory with rustup, cargo, Xcode command line tools, Python 3, CMake, Ninja, tar, unzip, curl and shasum. Setup uses a project-local Rust toolchain when the pinned version is unavailable. It finds Blood 0.0.25 via `BLOOD`, the project cache or PATH, and can install a verified local copy on Apple silicon. SDK source archives are verified against pinned SHA-256 digests. The first setup can require network access.

```sh
./setup.sh
./run.sh --offline --seed 1737324
./run.sh --frame  # Open the planting invitation. Equip Sustained or Deep before starting.
./run.sh --architect luna --guests sonnet
```

Rebuild the local app with `./build.sh`. For changes to the native Jolt or Detour bridge run `./native.sh` first. Set `VOWS_NATIVE_LIBS` to use another native build directory. The Rust build compiles the three Blood packages and the QuickJS and Effekseer adapters from current source. The local app’s binary accepts the same arguments.

```sh
"./Borrowed Sleep.app/Contents/MacOS/after-the-vows" --offline --seed 1737325
```

The three reference extraction seeds are 1737324, 1737325 and 1737326. A normal launch picks a fresh variant of the first. Use `DREAM_SEED` or `--seed` to repeat a setup. `--agents codex|luna|terra|sonnet` selects a preset. `--offline` disables live sessions. `VOWS_MUTE=1` starts muted. To substitute your own personal kick/chanson track (e.g., an Edith Piaf `.wav` recording) without modifying the repo, drop a `.wav` or 24 kHz mono s16le `.pcm` at `~/Library/Application Support/After the Vows GPUI/music/kick.wav` or set `VOWS_KICK_TRACK=/path/to/track.wav`; it plays in the ballroom and time-stretches through deeper dream layers, falling back to the built-in original chanson when absent. `--portable` switches from native presentation to a GPUI image surface. The latter uses window-relative mouse deltas. Both paths have been checked on Apple silicon. Other operating systems still need platform dependencies, a compatible Blood toolchain and their own build and input tests.

## Verification

```sh
./check.sh
./check.sh --headless
./run.sh --capture .scratch/proof
./run.sh --memory .scratch/inner
./run.sh --shot .scratch/detail.png --seed 1737324 \
  --rule "stage('dance')" --at 13.1 --from 0,1.63,2.58 --to 0,0.97,0 --size 1920x1200
./run.sh --sequence .scratch/dragon --seed 1737324 --at 1 \
  --from 4.7,2.6,7.3 --to 0,2.58,0 --edit "create('dragon',0,0)" --pan 8
ffmpeg -n -framerate 30 -i .scratch/dragon/frame-%04d.png \
  -c:v libx264 -crf 15 -pix_fmt yuv420p .scratch/dragon.mp4
./run.sh --offline --rehearse takes/attention.json --seed 1737324
./run.sh --offline --rehearse takes/descend.json --seed 1737325 --mastery 2 --at 0
./run.sh --offline --shot .scratch/recital.png --seed 1737325 --layer Mira/Ada/Nico
./run.sh --bench --size 2263x1414
./run.sh --bench --size 2263x1414 --quality balanced
./run.sh --bench-edits --seed 1737324 --size 2263x1414 --quality high
./run.sh --bench --take takes/descend.json --seed 1737325 --mastery 2 --size 2263x1414 --quality high
source ./env.sh
VOWS_TEST_HZ=60 cargo run --locked --features ui-checks -- --offline --seed 1737324 --smoke-native .scratch/cadence
source ./env.sh
VOWS_STRESS_SEEDS=720 cargo test --locked varied_full_receptions -- --ignored --nocapture
VOWS_ALBUM_SEEDS=462 cargo test --locked varied_albums -- --ignored --nocapture
```

- The [descent take](takes/descend.json) walks from the hotel through three guests, reads the keepsake and wakes three times. Use `--sequence .scratch/descend --take takes/descend.json` in place of `--rehearse takes/descend.json` to render the walk. The `--mastery` flag stages both training and dose for a capture (0 Light, 1 Sustained, 2 Deep). `--layer` stages the start of a shot at a particular guest or chain of guests. Neither option changes the saved profile.
- The [lantern take](takes/lanterns.json) follows the same route into Nico’s dream, places and undoes four lights, then wakes through all three layers. Run `./run.sh --offline --bench --take takes/lanterns.json --seed 1737325 --mastery 2 --size 2263x1414 --quality high`. The returns at frames 388, 393 and 398 show whether local changes force a parent room to rebuild.
- The [water take](takes/water.json) gathers the bride's double from the glasses in the ballroom and lets her fall: `./run.sh --offline --quality ultra --size 1920x1080 --seed 1737324 --sequence .scratch/water --at 1.5 --take takes/water.json`. The [rain take](takes/rain.json) gathers her out of a storm on the terrace. Use `--at 3 --rule "storm()" --from 1.4,1.63,-9 --to -0.4,1.35,-14 --take takes/rain.json` instead.
- For comparisons, use the same seed and size. The offscreen benchmark waits for the GPU on each frame. Optional `--quality ultra|high|balanced|performance` scales the supplied size for benchmarks, stills and sequences. The hidden native cadence test runs each preset at a simulated display refresh rate from 24 to 240 Hz and reports submission intervals, deferrals and host cost. It exercises GPUI and the native surface without measuring monitor scanout. Test runs ignore the player's saved profile.
- `--bench-edits` emits JSON lines with timings for each local edit, the following simulation tick and the first synchronized offscreen frame. The scene includes an active dance, dream transitions, moving constructs, placement and undo. Each new moving design has its own cold sample. Craft placements use fresh geometry on each repetition. Clearing weather starts with two seconds of settled snow. Each summary reports its sample count and only includes p95 for 20 or more samples. Model, window and display latency are outside this measurement.
- `--bench --take INPUT.json` follows the same player camera and inputs as `--sequence`. It warms the starting view for 12 frames with the clock still, then measures every frame including first visits and returns. Each JSON sample gives the zero-based frame, scene and depth. `crossing` marks the first frame in a different scene. `step_ms` includes inputs and two simulation ticks, `frame_ms` includes view preparation and GPU completion, and `total_ms` combines them. Samples are printed after playback, with no image readback, window, sound or model calls.
- The default checks exercise Blood, the Python bridge, all Rust packages, offscreen cameras and hidden GPUI interaction. Hidden sessions use no speakers, model providers or OS cursor capture. The portable pass saves composites including the HUD. The native pass checks actual presentations. `--headless` skips the GPUI windows and still needs a GPU adapter.
- `--shot` applies a validated rule at spawn, advances the actual simulation and sets the camera in metres after the specified time. `--album FILE.png` rebuilds the fictional family contact sheet. `--bench` measures synchronized offscreen gameplay and rendering, excluding window presentation and image readback.
- `--sequence DIR` writes 114 lossless PNGs to a new or empty directory for 3.8 seconds of playback at 30 fps. It uses the same setup as `--shot`, including `--rule`, `--at` and camera options. The recording starts with setup effects cleared. Optional `--edit JS` shows a pending request at 0.20 seconds and runs the rule at 1.35 seconds without calling a model. `--pan DEGREES` turns left for positive values and right for negative ones over the full clip. `--export-environment` saves the final scene’s landscape.
- `--rehearse INPUT.json` replays a take without rendering. Use `--sequence DIR --take INPUT.json` with the same seed to inspect the motion. The take contains an array of segments with `frames` at 30 fps, optional movement, a `request` in offline syntax, `press` or `hold`. The attention example uses a witnessed change, a warning, pursuit and escape through a breach. To replay a synthetic model rule with its original placement context, add `--rule JS --request TEXT --before-rule SECONDS`. The delay advances the simulation before applying the rule. `--at` advances it afterward.
- For a fresh synthetic Architect trial with a live account, run `DREAM_TEST_PLAYER_LINE='Make a revolving garden gate' DREAM_TEST_TOOL_TRACE=1 cargo test --locked --features ui-checks architect_probe -- --ignored --nocapture --test-threads=1` after sourcing `env.sh`. Tracing prints generated code. Use invented prompts and keep transcripts local.
- To check actual accounts use `./run.sh --agent-check .scratch/live`, optionally with `--agents sonnet`. This opts into three synthetic live turns. Only run ignored `bridge::live` tests when intending to use model quota.

## Where to make changes

- [Guest worlds](src/memories.json) define the host, cast, route stops, props, keepsake and art direction. [Descent and recall](src/memory.rs) transfer the active simulation. The mission’s `memories` block supplies its clue for each depth.
- [Cast, clues and objectives](../wedding/missions.json), [schedules and marks](../wedding/situations.json), [individual routines](../wedding/rounds.json) and [the nested story](../layers/in_frame.json) are compiled inputs. The current two kinds of mission have authored rules. Adding another story with the same structure can reuse them.
- [Scenery](../scenery/README.md) builds seeded geometry, sockets, materials and collision boxes. [Interaction](src/interaction.rs) validates proposed layouts before publishing an edit. [Navigation](src/navigation.rs) replans against changed geometry. The `js:` prefix accepts a bounded body in the same isolated QuickJS world editor used by the Architect.
- [Game](src/game.rs), [events](src/events.rs) and [wardrobe](src/wardrobe.rs) connect movement to actual performances for eight named people and 32 projections. [Journey](src/journey.rs) suspends each parent world along with its Jolt bodies. [Effekseer](src/sparks.rs) supplies short-lived sprite sprays, [fire](src/fire.rs) handles fuel and moisture, [basin](src/basin.rs) handles ripples and [liquid](src/liquid.rs) directs the fluid simulation.
- [Face generation](src/wardrobe/identity.rs) uses the level seed, scene and stable cast slot. Give each extra a slot from 8 onward and keep visitors in a stable order even off camera. [Portraits](src/render/portraits.rs) fits the eyes, skin, teeth and brows once per identity and shares the costume, hair ribbons and index buffers. Personal memories keep the dreamer and recast the other residents for rendering only. The portrait contract retains its named subjects.
- [Host](src/host.rs) owns window events. [Presentation](src/present.rs) isolates macOS surface and cursor code. [Rendering](src/render) uses WGSL and wgpu. [Bridge](src/bridge.rs) owns model processes and queues, and [personas](src/persona.rs) supply each actor’s local context.
- [People credits](../wedding/anatomy/Wardrobe/CREDITS.md) and notices accompany the meshes. The bundle contains the materials, effect license, original audio data compiled into the game and the Python bridge. Set `DREAM_RESOURCES` to an equivalent directory when working with an unbundled binary.

## Private play records

On macOS, find one folder per run under `~/Library/Application Support/After the Vows GPUI/Runs`. Other hosts use the XDG state directory. Override with `VOWS_RUNS`. The run begins when you enter the world. `Run.json` includes the latest status and selected models, `Transcript.md` records the exchanges and photographs, and `Gameplay.jsonl` is the structured timeline. These contain dialogue and spoilers. A run left in the playing state after a crash has its last saved timeline. The recorder covers game events and in-world camera prints. It never records the desktop.

Each sampled frame in `Gameplay.jsonl` carries a `layout_id`. The first sample for each revision contains a `layout` object with the final prop positions, procedural parts, removals and cuts for that layer. Use these coordinates to inspect where an edit landed. The original tool input may describe a spot someone walked into. The log is for diagnostics and does not resume a saved session.
