# The Dreamer

**[Play Borrowed Sleep](native/gpui/README.md)**. The current build uses GPUI, wgpu and Blood. Start with After the Vows. In The Glass Negative and Dead Air, press F near a guest to enter their world and R to return. In the Frame has its own three-layer story. The [mission catalog](native/wedding/missions.json), [nested story](native/layers/in_frame.json) and [scenery library](native/scenery/README.md) are the starting points for new work.

## Earlier design notes · Night Service

The notes below describe the original railway experiment and proposals. Use the current game's guide for controls and working features.

Can two players solve the same heist differently because the person protecting the secret has a mind of their own?

## A train leaves in three minutes

A passenger has stashed a witness statement in a station locker. You know their face. Only they know where it is. The station has a platform, a concourse, a bank of lockers and a lost property desk. Each area offers cover and at least two routes.

* **Extraction.** Recover the statement and board the train. Taking it from the right locker counts. A line of dialogue alone doesn't.
* **Inception.** Make the passenger decide to turn the statement in. Test that decision again after waking, in an ordinary station without the planted evidence. The target must be free to walk away.
* **Failure.** The train leaves, the target wakes, or the crowd catches you.

Give one passenger a reason to trust railway staff. Give another a reason to avoid them. Neither gets instructions about how to respond to any particular event. The first design test is whether a convincing PA announcement produces different, intelligible behavior.

## One interaction, two speeds

Point at a scene element and hold to borrow it. Point elsewhere and release to place it. A sampled door carries a destination, a loudspeaker carries a sound, a uniform carries social authority. Show the destination through the door, play the sound quietly in preview, or ghost the uniform over its wearer. Cancel by releasing over the source. The gesture works offline using ordinary game rules.

While holding, speak privately to the architect for a change you can't make by copying. “Make this door open behind the ticket desk.” Capture the object at press time, including its location, so turning away while talking doesn't change what “this” means. The agent returns a proposed edit. Preview it in the scene. If speech is slow, keep the proposal attached to the original object until the player commits or discards it. Never apply an old proposal automatically. Use a separate push-to-talk binding for speech the passenger can hear. Dictation can stand in for microphone integration during the first test.

Between requests, the architect can prepare plausible changes to nearby objects. Direct manipulation and prepared edits share one execution path. No agent round trip on release. No text box required.

## Runtime boundary

Start with a Bun process owning a fixed-step simulation and a Three.js client drawing interpolated snapshots. Preserve the existing hotel as a control. The client sends input. Two independent persistent model sessions use narrow game tools. Neither needs shell, file access or the other session's history.

| Participant | Receives | Can do |
| --- | --- | --- |
| Human | Rendered sights, sound, private architect channel | Move, observe, commit edits, talk, handle props |
| Architect | Public brief, observed objects, aimed references, approved asset catalog | Propose edits and preview consequences |
| Passenger | Private biography, goals, memories, perceived sights and sounds | Choose ordinary actions such as walk, examine, conceal, speak, question or leave |
| Simulation | Full state including secret placement and witnesses | Enforce rules, run movement and crowd AI, score outcomes |

Give the passenger mundane observations such as “The sign now says Platform 4.” Never send “the player edited a sign,” raw scene diffs, developer messages or the layer index. Feed them events they could perceive, including conflicting evidence if they saw the old sign. Use ordinary action continuations while the model thinks. Invalidate a planned action if its object disappears. The passenger has no general-purpose tool with which to inspect the simulation.

### Minimal edit surface

Start with reconnecting doors, changing a sign and replaying a sampled sound. An example architect reply follows.

```json
{
  "proposal": "p17",
  "scope": "scene-8",
  "requires": [{"id":"door-5","version":3},{"id":"landing-2","version":1}],
  "ops": [{"op":"connect","door":"door-5","destination":"landing-2"}]
}
```

Scope is an opaque capability. The server resolves references against the architect's observed set, checks placement, occupancy and reachability, then stages geometry, collision, sound paths and navigation together. Commit all changes on one tick or reject and refresh the preview. Recheck witnesses at commit time. A new witness raises risk, never silently invalidates a valid edit. No writes to beliefs, inventory contents, private rooms by guessed ID, or mission results. Undo is another visible change.

Preload modular assets. Prepare heavier generated layouts away from the active simulation, then register them as rooms. Keep a slower authoring path for genuinely new behaviors. Don't compile arbitrary agent code in the live process.

### Suspicion without inference

Each bystander remembers recently observed landmarks. A direct witness of a change stops and looks. An inconsistency discovered later earns less attention. More edits create a low background disturbance, even when unseen. Nearby bots investigate, converge and eventually chase. Show this with synchronized glances, interrupted conversations and blocked paths. The passenger can observe the crowd's reaction and draw their own conclusion independently.

### Dreams inside dreams

Store each layer as a parent snapshot, local time scale, event log, occupants and a policy for which memories or sounds can cross back. Keep characters' knowledge separate from the world's state. A wake transition can restore the parent or enter a convincing copy. Use identical controls and presentation in both. Give the player a fair way to test reality, for example a personal object they deliberately altered before going under. Defer nesting until a single layer is fun.

## What to measure before changing languages

Log aim, speech end, transcript ready, agent reply, preview ready, commit and first rendered frame separately. Initial targets, unmeasured, are a preview on the next frame for a cached interaction and under 50 ms from commit to visible result on the local machine. Record p50 and p95, frame stalls, stale operations and failed navigation. Replay the same scene and inputs when comparing implementations.

Blood is a candidate for a measured CPU bottleneck such as layout validation. Compare its native or WASM implementation against the same TypeScript workload, including boundary costs. The [Blood README](https://github.com/anomalyco/blood/blob/dev/README.md) describes early pre-alpha status and incremental checks. Those figures don't measure live world updates.

## First playtest

Run the same scenario with and without an intervention for each backstory. Randomize the locker between pairs. Keep the target's private account available for post-run debugging only. Track whether the player inferred a useful next move from body language, how often they stopped moving to issue commands, and whether the target acted on evidence it could actually perceive. If everyone simply follows a glowing marker, remove it. If every passenger takes the same path, inspect the observations and action choices before writing more levels.
