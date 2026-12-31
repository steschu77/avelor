//! What reading one document may take in all, so that a small file can't
//! make it take gigabytes or hours. The limits lie far above what real PDFs
//! need; past one, reading stops and the document fails.

use std::cell::Cell;

/// What a document fails with once it is over its budget.
pub(crate) const OVER: &str = "a PDF that takes too much to read";

// ----------------------------------------------------------------------------
#[derive(Clone, Copy, Debug)]
pub(crate) enum Cost {
    /// Bytes copied out of the file or decoded.
    Bytes,
    /// Glyphs shown.
    Glyphs,
    /// Codes a CMap or a font's widths define.
    Codes,
}

// ----------------------------------------------------------------------------
#[derive(Debug)]
pub(crate) struct Budget {
    /// By `Cost`.
    limits: [usize; 3],
    spent: [Cell<usize>; 3],
    over: Cell<bool>,
}

impl Default for Budget {
    // ------------------------------------------------------------------------
    fn default() -> Budget {
        Budget::new([1 << 30, 8 << 20, 4 << 20])
    }
}

impl Budget {
    // ------------------------------------------------------------------------
    /// A budget of `limits`, by `Cost`.
    pub fn new(limits: [usize; 3]) -> Budget {
        Budget {
            limits,
            spent: Default::default(),
            over: Cell::new(false),
        }
    }

    // ------------------------------------------------------------------------
    /// Spend `n` of `cost`; false once the document is over its budget.
    pub fn spend(&self, cost: Cost, n: usize) -> bool {
        let spent = &self.spent[cost as usize];
        spent.set(spent.get().saturating_add(n));
        if spent.get() > self.limits[cost as usize] {
            self.over.set(true);
        }
        !self.over.get()
    }

    // ------------------------------------------------------------------------
    pub fn over(&self) -> bool {
        self.over.get()
    }
}
