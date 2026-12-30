# Current game · Borrowed Sleep

Read [the GPUI guide](gpui/README.md) for controls, provider options, reproduction commands and build steps. Run `cd gpui && ./setup.sh` for a clean native build. The Rust game uses the [wedding data](wedding/missions.json), the [guest worlds](gpui/src/memories.json), the [three-layer story](layers/in_frame.json) and [procedural scenery](scenery/README.md). Launch the current game from `gpui` with `./run.sh`.

# Night Service · archived Swift prototype

The rest of this page covers the earlier station game. Its setup and control scheme apply to that prototype.

Run `./build.sh && open -n "Night Service.app"` on Apple Silicon with Xcode. The first build downloads a project-local Blood 0.0.25 archive and checks it against release checksums. Blood owns the simulation, collision, passenger destinations, suspicion and extraction. AppKit and SceneKit host the native window, 3D station and agent processes.

Walk with WASD, sprint with Shift. Click to capture mouse look or use the arrow keys. Escape pauses and releases the pointer. Approach the gold passenger and press E to speak. Tab opens a separate private architect input. Return sends, Escape cancels. Use E at a locker, or F to talk if the passenger is beside it. Command-R starts over. The next round switches backstory. The controls are keyboard-first, with normal native text fields for dictation.

## Sessions

The Architect and Passenger menus select models independently. Each role gets its own warm process, instructions, tools and conversation for one dream. Codex uses isolated app-server threads with priority requested. Sonnet uses standard Claude Code stream-json and a private local MCP server. Both use installed CLI accounts for remote inference. The host needs Python 3 and recent versions of the CLIs. No microphone recording is built in.

Edit the files in [roles](roles/) and rebuild to change a character. The passenger receives its SOUL.md, shared passenger rules and MEMORY.md with the round's private locker number substituted. The architect gets only its own brief, current public station conditions and your private request. The passenger sees the resulting station event. On model switch or reconnect the game carries over up to 12 recent entries from that role only. New dreams discard both contexts.

Dialogue streams as it arrives. Only the passenger's act tool can walk to the locker, hide, depart, wait, watch, or hand over a key in reach. The simulation validates actions and advances the passenger at 30 Hz. Guessing before access cannot recover the document. Suspicion is capped at 100.

## Live rules

The Architect writes short JavaScript rules through rewrite_world. The first build also downloads a pinned QuickJS-ng archive. Rules run locally with bounded time, memory and object counts. Blood keeps control of the mission and consumes physics parameters. Ask for reversed gravity, lanterns orbiting you, or a gradual snowstorm. Ask the Architect to undo an edit or reset all edits. Station announcements are text. Delays extend the actual departure deadline in simulation minutes. Cancellation stops the clock and prevents boarding. The PA has battery backup during a blackout.

See roles/architect/SOUL.md for the API. Add reusable scenery to assets/catalog.json and rebuild. Each part is [x,y,z,width,height,depth,hexColor] in local metres. Spawned props are visual only.

## Recordings

⌘J opens ~/Library/Application Support/Night Service/Runs. Each dream has a local transcript, timestamped events including rule source, diagnostics and sampled 3D state. ⌘O opens Replay.jsonl for offline scrubbing without executing saved code or contacting models. These files include private requests and spoilers. Delete unwanted run folders after closing the game.

Running.json marks an active session. The next launch checks for dead processes and writes Interrupted.txt with a matching local macOS crash report path when available. Diagnostics.jsonl tracks the build, process, heartbeats, slow frames, tool calls and response latency.

## Checks

./build.sh runs Blood tests. ./build.sh --input-test builds a separate checks app for movement, focus, extraction, script limits, replay and interruption detection. Use --snapshot for offline 3D frames or --test for live agents with provider quota. Test recordings live under .scratch/testRuns.

## Platform 7

Live scripts can combine weather.rain({intensity:1}), station.power.disconnect(), station.platform.repeat(Infinity) and station.gravity.rotate(90,over(8)). The canopy shelters the platform until w.roof=false. The train has its own supply. Emergency strips default to a three-second delay. The passenger gets current conditions on every turn. Looping wraps the player at either end with adjacent copies of the static architecture. Sideways acceleration affects the player, while luggage follows vertical motion. These are station-specific systems.

## Suspicion

The Architect assigns each edit a weight from 0 (routine) to 4 (impossible). The game waits for the first visible difference relative to the unedited scene at the same simulation time. The subconscious rolls once, with a minimum severity for physical impossibilities. Routine events are free. A dream score of 100 ends the run. Diagnostics record the weight, random draw and outcome.

The passenger receives the observed event and current conditions. The passenger can assess an event privately using observe or include an assessment with a physical action. That score affects their future judgments independently of dream collapse. Both scores reset with a new dream and are recorded in replay frames.

An unknown delay holds departure and closes boarding while the rest of the world keeps running. Use station.service.hold(message) to hold, station.service.delay(minutes,message) to replace the hold with a timed extension, or station.service.delay(0,message) to resume the remaining countdown. Only station.service.fake(message) deliberately announces a delay without changing service. The legacy announcement fallback recognizes common English delay and cancellation phrases.

## Passenger routines

The simulation moves people between conversations. Snow or broken heaters send Vera toward the bench. A cancellation, indefinite hold or hour-long delay starts a search for a ride. Before leaving, Vera normally checks left luggage. High personal suspicion can make her avoid revealing the locker. Lin has a different obligation and may stay put. Plans and model actions are logged separately. The ambient passengers use timed walks and gestures with no model calls.

Tell the passenger something to try to influence their belief. Use the Architect to actually change availability using station.taxis.close() or station.taxis.open(). The passenger can reconsider a ride without changing the sign. station.heaters.off() and station.heaters.on() control heating.

After building the check bundle with ./build.sh --input-test, run .scratch/NightServiceChecks.app/Contents/MacOS/NightServiceChecks --test --journey for the live snow, cancellation, taxi interruption and locker scenario. This uses provider quota.
