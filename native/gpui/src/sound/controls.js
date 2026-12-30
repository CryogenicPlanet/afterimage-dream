// Diegetic spatial foley cues usable in normal edits, tool callbacks,
// prop mechanisms, and queued actions.
(() => {
  const KINDS = new Set([
    "bell", "knock", "clatter", "rattle", "shutter", "click",
    "glass", "metal", "ceramic", "step", "scuff",
    "strike", "whoosh", "hiss",
  ]);
  const OPTIONS = new Set(["at", "range", "volume", "pitch"]);
  const MAX_PER_RULE = 4;
  const MAX_COORD = 512;

  function fail(message) {
    const err = Error(message);
    err.soundValidation = true;
    return err;
  }

  globalThis.sound = function sound(kind, options) {
    if (typeof kind !== "string" || !kind.trim()) {
      throw fail("Pass a sound effect name like 'bell', 'knock', 'clatter' or 'shutter'.");
    }
    const normalized = kind.trim().toLowerCase();
    if (!KINDS.has(normalized)) {
      throw fail(
        "Unknown sound '" + kind + "'. Use one of: " + Array.from(KINDS).join(", ") + "."
      );
    }
    if (
      options !== undefined &&
      (options === null || typeof options !== "object" || Array.isArray(options))
    ) {
      throw fail("Pass an options object {at, range, volume, pitch} to sound().");
    }
    const opts = options ?? {};
    for (const key of Object.keys(opts)) {
      if (!OPTIONS.has(key)) {
        throw fail("Unknown sound option '" + key + "'. Use at, range, volume, or pitch.");
      }
    }
    let at = null;
    let slotProp = null;
    if (opts.at !== undefined && opts.at !== null) {
      const target = opts.at;
      if (player && target === player) {
        if (
          !Number.isFinite(player.x) ||
          !Number.isFinite(player.y) ||
          !Number.isFinite(player.z)
        ) {
          throw fail("Player position is not finite.");
        }
      } else if (Array.isArray(target)) {
        if (target.length !== 3 || !target.every(Number.isFinite)) {
          throw fail("Use [x,y,z] with finite numbers for sound at.");
        }
        at = [target[0], target[1], target[2]];
      } else if (typeof target === "object") {
        const resolved = switches.get(target) ?? target;
        if (w.props.includes(resolved)) {
          const p = positionOf(resolved);
          at = [p.x, p.y, p.z];
          slotProp = resolved;
        } else if (
          Number.isFinite(target.x) &&
          Number.isFinite(target.y) &&
          Number.isFinite(target.z)
        ) {
          at = [target.x, target.y, target.z];
        } else {
          throw fail("Use at: player, hit, self, a prop, or [x,y,z].");
        }
      } else {
        throw fail("Use at: player, hit, self, a prop, or [x,y,z].");
      }
      if (at && !at.every(v => Number.isFinite(v) && Math.abs(v) <= MAX_COORD)) {
        throw fail("Keep sound coordinates finite and within ±" + MAX_COORD + " m.");
      }
    }
    const range = opts.range === undefined ? 8 : opts.range;
    if (typeof range !== "number" || !Number.isFinite(range) || range < 0.5 || range > 24) {
      throw fail("Use a finite sound range from 0.5 to 24 metres.");
    }
    const volume = opts.volume === undefined ? 0.8 : opts.volume;
    if (typeof volume !== "number" || !Number.isFinite(volume) || volume < 0.05 || volume > 1) {
      throw fail("Use a finite sound volume from 0.05 to 1.");
    }
    const pitch = opts.pitch === undefined ? 1 : opts.pitch;
    if (typeof pitch !== "number" || !Number.isFinite(pitch) || pitch < 0.5 || pitch > 2) {
      throw fail("Use a finite sound pitch from 0.5 to 2.");
    }
    let count = 0;
    for (const e of edits) {
      if (e.kind === "sound") count++;
    }
    if (count >= MAX_PER_RULE) {
      throw fail("Emit at most " + MAX_PER_RULE + " sounds per edit.");
    }
    const cue = slotProp
      ? {
          kind: normalized,
          at,
          get slot() {
            const i = w.props.indexOf(slotProp);
            return i >= 0 ? i : null;
          },
          range,
          volume,
          pitch,
        }
      : { kind: normalized, at, range, volume, pitch };
    edits.push({ kind: "sound", cue });
  };
})();
