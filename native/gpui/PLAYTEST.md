# Borrowed Sleep playtest

## Training and dream travel · 30 December 2026

1. On a new profile, select **In the Frame**. Enter, movement and clicking should leave you at the invitation. Choose **After the Vows** and solve it. The tutorial stays in the hotel.
2. Select **The Glass Negative** with Light. Face a named guest and press **F**. Find the keepsake, use **E**, check the clue with **N** and close the notebook. Check that another dive is unavailable. Return with **R**. Visit a different guest, bring the second clue back and win.
3. Select **In the Frame** again. The invitation should still block entry until you choose Sustained with **C** or click the dose. Select **Dead Air** and choose Sustained. Dive through two different guests and examine the second guest’s keepsake. Return twice. Check the parent clocks, local edits and notebook. Repeat for different second guests. A kick on the way out keeps the notes but cancels training for that trip.
4. After three different wins and four different second-layer recoveries on wins, restart the app. Check that Deep is now available and Light is still selected by default. Choose Deep in an extraction. Try Mira → Ada → Nico, examine the lyre and wake three times.

## After the Vows playtest · 28 December 2026

The installed copy lives at `~/general/games/Borrowed Sleep.app`. See the [field guide](README.md) for controls, launch flags, file locations and repeatable checks. Use **P** on the invitation to choose a provider. The clock starts on entry.

## 29 December · Seeing the Architect at work

- On seed `613998`, try “the carpet should catch fire as they prepare to dance” at 2:56 elapsed. The couple are gathering. The local edit ignites the runner on the next tick. Delay the dance first and the cue follows the new call. A late preparation order expires with a visible reason.
- Ask for a custom change, then “in 30 seconds make it snow”. Keep walking, open Tab and cancel only the snow. The first order stays live. Try “in 1 second soak the carpet and ignite the carpet” on dry cloth. The HUD and history should both report the partial result.
- Both GPUI paths passed the input and presentation checks. 105 offline game tests and Clippy passed. The hidden window test uses a controlled response to reproduce a retry and a cancellation. A separate live Architect test prepared a change in 3.11 seconds and applied it after the shutter at 142.02 seconds of play.

## 29 December · Architect queue

In the first story, open Tab during the group photograph and ask for a slight tear in Mira’s hem after the photo. Open Tab again to see the pending change. Turn the lights off, then restore them. The photo resumes. Mira notices the snag only after the group disperses. Repair it with “mend Mira’s dress”. The previous playthrough stays on its original binary until closed.

- The regression playthrough submits the order at 2:04. With steady lighting the original group shot finishes at 2:22. The log test checks the order, completion, applied receipt and frame state. The signed release rendered the hem before and after that point.
- Both hidden GPUI paths submitted a queued edit during the first dance and verified it after the dance. All 92 offline game tests, 21 supporting Rust tests, five cached Blood checks, three Python tests and Clippy passed. A concurrent release compile coincided with one QuickJS time-budget failure. The full check with four test threads and a separate standard parallel game run both passed. Run builds and timing checks separately for measurement.
- A synthetic live Codex Architect turn prepared a future gravity change in 3.48 seconds. It applied at 142.02 seconds of play. This measures a single turn. The offline tests also simulate delayed replies, a disconnected bridge and cancellation before and after tool acceptance.
- The queue is local to the active game and dream layer. A fresh run starts empty. Pending changes and their results are visible in the private run logs. The supported scene triggers and controls are in the [field guide](README.md#queue-a-change).

## Things to try

- **First visit.** Start After the Vows. Ask a guest to check the tags in the garage and return to you. Follow at a distance, or open a shortcut while they are walking. See how the answer changes if they arrive in darkness.
- **Second visit.** Call the dance with the Architect. Watch the people who leave the dance floor. Compare what a confidant will say in a crowd with what they will say in private.
- **In the Frame.** Visit Mira's station dream, then enter Ada’s dream. Leave a physical change in each world. Check the clock and your edits on the way back up. See whether the wedding photograph changes.
- **Stress the illusion.** Change gravity, tip a candle, soak the rug, carve a small sightline, then widen it into a shortcut. Ask the Architect for an instrument that isn't in the catalog. Observe who could see the changes and how the room reacts.

## What ran

| Check | Result |
| --- | --- |
| Native Metal surface and portable GPUI image path, on macOS | 86 presentations each. Both drove the hidden window through movement, conversation, world edits, dance, notebook, pause, a solved extraction, restart and the nested ending. |
| Offline suites | 74 game, 20 supporting Rust, 5 Blood and 3 Python checks passed. The Blood runner reused its results for unchanged inputs. Clippy passed with warnings treated as errors. |
| Complete wedding simulations | 720 seeds with 40 people. Each reached its scheduled scenes and exposed the opportunity. Minimum sampled centre spacing was 0.57 m. In every run the guest performed the clue action within 1.6 m of the designated spot for at least 11 s in total. |
| Three-layer simulations | 462 endings with entry times from 0 to 232 s. The timer, mirror and porter each completed 154 times. These simulations move the test camera to interaction points. Separate controller tests walk to the targets. |
| Live local agent sessions | The Codex pair and Sonnet each identified a witness clue, recalled the visitor’s name, followed the player and built a telescope. Four additional Codex tests covered private disclosure, reacting to weather and gravity, a nested conversation and a guest bringing evidence back. |
| Private records | The two hidden playthroughs each saved a solved extraction and a solved nested run with two PNG prints. A test checked that an adjusted placement survives removal and restoration in the recorded layouts. |
| Rendering | The locally signed bundle produced 36 stills. On this M4 Max, 120 synchronized offscreen frames at 2263 × 1414 took 7.69 ms median and 8.20 ms at the 95th percentile. This includes simulation, animation and GPU completion. Presentation, image readback, input latency and model calls are outside that measurement. |

## Boundaries

The three extractions share a wedding venue. The nested mission uses authored rooms and a defined idea to plant. The Architect can combine validated parts into new solids, change existing objects and use the physical actions supplied by the engine. A generated machine still needs a behavior for it to work. Live replies varied by model and took seconds. Common local effects do not wait on a provider.

The sound mix was checked offline. Physical speakers, microphone input, other operating systems and a human playthrough remain unverified. Gameplay records are local diagnostics with spoilers. They contain the player’s words and the resulting changes. They support diagnosis after a run ends. Resuming a saved run is outside the current build.

