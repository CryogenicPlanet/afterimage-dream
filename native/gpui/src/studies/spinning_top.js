// Non-kit demonstration: an invented wooden spinning top, two tin pins, and
// an irregular faceted block — all built from primitives and opted into Jolt.
const top = buildHere("Wooden Top", [
  drum("brass#d9a85c", [[0, 0], [0.008, 0.014], [0.016, 0.028]]),
  drum("wood#8c4a27", [[0.016, 0.026], [0.082, 0.072], [0.078, 0.094], [0.022, 0.112]]),
  drum("gold", [[0.018, 0.108], [0.011, 0.165], [0.015, 0.178], [0, 0.184]]),
]);
loose(top, { spin: [0, 34, 0], friction: 0.35, angularDamping: 0.03 });
interact(top, {
  label: "Inspect spinning top",
  onUse: "self.state += 1; self.label = 'Spun ' + self.state + 'x';",
});

const pinParts = () => [
  drum("metal#c7cdd6", [
    [0.034, 0], [0.044, 0.045], [0.042, 0.11], [0.024, 0.175],
    [0.021, 0.215], [0.031, 0.25], [0.022, 0.275], [0, 0.285],
  ]),
  hoop("brass", [0, 0.195, 0], 0.024, 0.004),
];
const pinA = buildHere("Tin Pin A", pinParts());
loose(pinA, { restitution: 0.28, friction: 0.48 });

const pinB = buildHere("Tin Pin B", pinParts());
loose(pinB, { restitution: 0.28, friction: 0.48 });

const block = buildHere("Timber Block", [
  box("wood#5f3b26", [0, 0.07, 0], [0.22, 0.14, 0.16], 0.012),
  box("brass", [0.035, 0.155, -0.02], [0.11, 0.045, 0.09], 0.006, [0, 22, 0]),
]);
loose(block, { friction: 0.62, restitution: 0.14 });
