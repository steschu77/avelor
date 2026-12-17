// The jobs panel (#jobs): a card per job the host runs, from its `job`
// events (api.md#events), removed a short while after it ends.
// A job that can be stopped has a Stop button while it runs, one that can be
// paused Pause or Resume beside it. One the user
// started tells its result in the status bar (`answered`), so its card
// goes after `JOB_REMOVE_DELAY_MS`, as one without a summary does.

import { $, accEl } from '../core/dom.js';
import { rpcOn } from '../core/rpc.js';
import { rpcCall } from '../core/rpc.js';
import { t, textOf } from '../core/text.js';
import { iconEl } from '../ui/icons.js';

const jobCards = new Map(); // job id -> card element
const JOB_REMOVE_DELAY_MS = 1500;
const JOB_SUMMARY_DELAY_MS = 8000;

// Show `job` ({ id, label, state, done, total, summary, waiting?, why?,
// stoppable, pausable, answered }): its card, made on the first event. After the
// count comes how it stands (`jobNote`); a card with a summary stays a while longer, so it
// can be read, unless the status bar tells it (`answered`).
function renderJob(job) {
  let el = jobCards.get(job.id);
  if (!el) {
    el = accEl('div', 'job');
    el.innerHTML = `
      <div class="job__head"><span class="job__name"></span><span class="job__buttons push"></span></div>
      <div class="progress"><i style="width:0%"></i></div>
      <div class="job__details label"></div>`;
    $('jobs').appendChild(el);
    jobCards.set(job.id, el);
  }
  el.querySelector('.job__name').textContent = textOf(job.label);
  const pct = job.total > 0 ? Math.round((job.done / job.total) * 100) : 100;
  el.querySelector('.progress > i').style.width = `${pct}%`;
  const note = jobNote(job);
  el.querySelector('.job__details').textContent = note
    ? `${job.done} / ${job.total} \u00B7 ${note}` : `${job.done} / ${job.total}`;
  el.classList.toggle('is-paused', job.state === 'paused');
  renderJobButtons(el, job);

  if (job.state === 'done') {
    jobCards.delete(job.id);
    el.classList.add('is-done');
    const read = job.summary.length && !job.answered;
    setTimeout(() => el.remove(), read ? JOB_SUMMARY_DELAY_MS : JOB_REMOVE_DELAY_MS);
  }
}

// How the job stands, in words: paused and why, what it waits for, or an ended
// job's summary.
function jobNote(job) {
  if (job.state === 'stopping') return t('job.stopping');
  if (job.state === 'pausing') return t('job.pausing');
  if (job.state === 'paused') return [t('job.paused'), job.why && textOf(job.why)].filter(Boolean).join(': ');
  return textOf(job.waiting ?? job.summary);
}

// The card's buttons: Pause, or Resume while it is paused, and Stop, each while
// the host takes it.
function renderJobButtons(el, job) {
  const paused = job.state === 'paused' || job.state === 'pausing';
  const wanted = [
    job.pausable && !paused && ['pause_job', '#i-pause', t('job.pause')],
    job.pausable && paused && ['resume_job', '#i-play', t('job.resume')],
    job.stoppable && ['cancel_job', '#i-stop', t('job.stop')],
  ].filter(Boolean);
  const buttons = el.querySelector('.job__buttons');
  const shown = wanted.map(([cmd]) => cmd).join(' ');
  if (buttons.dataset.shown === shown) return; // the focus stays on them
  const focused = buttons.contains(document.activeElement);
  buttons.dataset.shown = shown;
  buttons.replaceChildren(...wanted.map(([cmd, icon, title]) => {
    const button = accEl('button', 'icon-btn icon-btn--quiet');
    button.append(iconEl(icon));
    button.type = 'button';
    button.title = title;
    button.addEventListener('click', () => {
      button.setAttribute('aria-disabled', 'true');
      rpcCall(cmd, { id: job.id }).catch(() => {}); // ended meanwhile
    });
    return button;
  }));
  if (focused) buttons.firstElementChild?.focus();
}

rpcOn('job', renderJob);
