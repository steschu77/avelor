// The page's observable store (architecture.md#page-state): `setState`
// merges an update and calls each subscriber whose selected value changed
// (`Object.is`); `subscribe` also calls it once at once. A subscriber to
// several values selects them with an array of selectors: it is called when
// any of them changed, with all of them as an array. A subscriber that
// throws doesn't keep the others from being called: its error is reported as
// uncaught (`reportLater`), so the status bar shows it.

export function createStore(initialState) {
  let state = initialState;

  const subscribers = new Set();

  function getState() {
    return state;
  }

  function setState(update) {
    state = {
      ...state,
      ...update
    };

    notify();
  }

  function notify() {
    subscribers.forEach(subscriber => {
      const newSelectedValue =
        subscriber.selector(state);

      // only notify if selected value changed
      if (subscriber.changed(
        subscriber.currentValue,
        newSelectedValue
      )) {
        subscriber.currentValue =
          newSelectedValue;

        try {
          subscriber.listener(
            newSelectedValue,
            state
          );
        } catch (error) {
          reportLater(error);
        }
      }
    });
  }

  function subscribe(selector, listener) {
    const several = Array.isArray(selector);
    const select = several ? s => selector.map(one => one(s)) : selector;
    const subscriber = {
      selector: select,
      changed: several
        ? (before, now) => now.some((value, i) => !Object.is(before[i], value))
        : (before, now) => !Object.is(before, now),
      listener,
      currentValue: select(state)
    };

    subscribers.add(subscriber);

    // immediate first run
    listener(
      subscriber.currentValue,
      state
    );
  }

  return {
    getState,
    setState,
    subscribe
  };
}

// Throw `error` again once the current task is done, so the window's `error`
// event gets it, as if it was never caught.
export function reportLater(error) {
  queueMicrotask(() => {
    throw error;
  });
}
