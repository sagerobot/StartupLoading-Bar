/**
 * Render order for the bar: completed apps packed left in the order they
 * launched, then not-yet-launched apps in their given (predicted) order. No
 * gaps. Launched ids not present in `givenOrder` are ignored.
 */
export function renderOrder(givenOrder: string[], launchedOrder: string[]): string[] {
  const launchedSet = new Set(launchedOrder);
  const known = new Set(givenOrder);
  const launched = launchedOrder.filter((id) => known.has(id));
  const pending = givenOrder.filter((id) => !launchedSet.has(id));
  return [...launched, ...pending];
}
