// A clock the test turns: Date.now and setInterval follow `later`. A test
// file imports it before the page's modules, which set their intervals as
// they load.

const intervals = [];
let now = Date.now();

Date.now = () => now;
globalThis.setInterval = (run, every) => intervals.push({ run, every, next: now + every });

// `ms` pass, each interval run at its times.
export function later(ms) {
  const end = now + ms;
  for (;;) {
    const next = Math.min(...intervals.map(i => i.next));
    if (next > end) break;
    now = next;
    for (const i of intervals) {
      if (i.next > now) continue;
      i.next += i.every;
      i.run();
    }
  }
  now = end;
}
