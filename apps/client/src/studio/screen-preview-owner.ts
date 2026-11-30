// Only one exported screen preview plays at once, including across Library rows.
let owner: (() => void) | undefined;
export function claimScreenPreview(pause: () => void) {
  if (owner !== pause) owner?.();
  owner = pause;
  return () => {
    if (owner === pause) owner = undefined;
  };
}
