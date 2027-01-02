import { equal, test } from './harness.js';
import { everyNewDay, setClockDay, timeNow } from '../../static/core/clock.js';
import { localDay, relativeDay } from '../../static/core/format.js';

// The timeouts waiting, run by the test.
const timers = [];
globalThis.setTimeout = (run, ms) => timers.push({ run, ms });

const timeOf = date => [date.getHours(), date.getMinutes()];

test("without a day set it is this PC's time", () => {
  const before = Date.now();
  const now = timeNow().getTime();
  equal(now >= before && now <= Date.now(), true);
});

test("a day set has this PC's time of day", () => {
  setClockDay('2024-02-29');
  const [before, now, after] = [new Date(), timeNow(), new Date()];
  equal(localDay(now), '2024-02-29');
  equal([timeOf(before), timeOf(after)].some(time => String(time) === String(timeOf(now))), true);
  equal(relativeDay(new Date(2024, 2, 1)), 'tomorrow');
  setClockDay(null);
  equal(localDay(timeNow()), localDay(new Date()));
});

test('a new day is told at midnight, and when another is set', () => {
  let told = [];
  everyNewDay(() => told.push('a'));
  everyNewDay(() => told.push('b'));
  equal(timers.length, 1);
  setClockDay('2024-02-29');
  setClockDay('2024-02-29');
  equal(told, ['a', 'b']);
  setClockDay(null);
  equal(told, ['a', 'b', 'a', 'b']);

  told = [];
  const { run, ms } = timers.pop();
  equal(ms > 0 && ms <= 25 * 3600e3 + 1000, true);
  run();
  equal([told, timers.length], [['a', 'b'], 1]);
});
