// The vault's clock (the host's `clock.rs`): this PC's, or a day the host sets
// (the `vault` event's `today`) with this PC's time of day. Whatever means
// today or now of the vault asks it; only timers, and the times of what is
// outside the vault, go by `Date` itself.

let day = null; // the day set, as [year, month, day], or null

// ----------------------------------------------------------------------------
export function timeNow() {
  const time = new Date();
  if (!day) return time;
  const [y, m, d] = day;
  return new Date(y, m - 1, d, time.getHours(), time.getMinutes(), time.getSeconds());
}

// ----------------------------------------------------------------------------
// What shows today moves on (the calendar's grid, the dashboard): each `fn`
// runs just after every local midnight, and when the clock is set to another
// day.
const movesOn = [];

export function everyNewDay(fn) {
  if (!movesOn.length) awaitMidnight();
  movesOn.push(fn);
}

const newDay = () => movesOn.forEach(fn => fn());

function awaitMidnight() {
  const now = new Date();
  const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  setTimeout(() => {
    newDay();
    awaitMidnight();
  }, tomorrow - now + 1000);
}

// ----------------------------------------------------------------------------
// Set the clock to the day `text` (`YYYY-MM-DD`), or back to this PC's (null).
export function setClockDay(text) {
  const set = text ? text.split('-').map(Number) : null;
  if (String(set) === String(day)) return;
  day = set;
  newDay();
}
