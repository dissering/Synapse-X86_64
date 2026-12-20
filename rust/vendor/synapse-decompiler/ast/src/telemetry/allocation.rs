//! Allocation-event attribution, never allocation ownership or retained heap.
//! Hooks use constant-initialized, destructor-free TLS only: no environment,
//! RefCell, locks, heap allocation, formatting or normal telemetry calls.
use serde::Serialize;
use std::{
    alloc::{GlobalAlloc, Layout},
    cell::Cell,
    marker::PhantomData,
    rc::Rc,
};

macro_rules! counter_fields {
    ($($field:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
        pub struct Counts {
            $(pub $field: u64,)+
            /// Saturation or an invalid nested subtraction makes this partial.
            pub incomplete: bool,
        }
        impl Counts {
            pub fn difference(self, before: Self) -> Self {
                let mut incomplete = self.incomplete || before.incomplete;
                Self {
                    $($field: self.$field.checked_sub(before.$field).unwrap_or_else(|| {
                        incomplete = true;
                        0
                    }),)+
                    incomplete,
                }
            }
            pub fn add(&mut self, other: Self) {
                self.incomplete |= other.incomplete;
                $(self.$field = self.$field.checked_add(other.$field).unwrap_or_else(|| {
                    self.incomplete = true;
                    u64::MAX
                });)+
            }
        }
        struct Counters {
            $($field: Cell<u64>,)+
            incomplete: Cell<bool>,
            suppressed: Cell<bool>,
            recording: Cell<bool>,
        }
        impl Counters {
            const fn new() -> Self {
                Self { $($field: Cell::new(0),)+ incomplete: Cell::new(false),
                    suppressed: Cell::new(false), recording: Cell::new(false) }
            }
            fn snapshot(&self) -> Counts {
                Counts { $($field: self.$field.get(),)+ incomplete: self.incomplete.get() }
            }
            fn add(&self, field: &Cell<u64>, amount: u64) {
                field.set(field.get().checked_add(amount).unwrap_or_else(|| {
                    self.incomplete.set(true);
                    u64::MAX
                }));
            }
        }
    };
}
counter_fields! {
    allocation_calls, reallocation_calls, deallocation_calls,
    requested_bytes, deallocated_bytes, reallocated_old_bytes, failed_allocations,
}

thread_local! { static COUNTERS: Counters = const { Counters::new() }; }

#[inline]
pub fn snapshot() -> Counts {
    COUNTERS.try_with(Counters::snapshot).unwrap_or(Counts {
        incomplete: true,
        ..Counts::default()
    })
}

/// Exclude profiler bookkeeping, census, aggregation and export from application
/// counts. This guard is non-Send and nestable; restoration also runs on unwind.
pub struct Suppress(Option<bool>, PhantomData<Rc<()>>);
impl Suppress {
    #[inline]
    pub fn new() -> Self {
        Self(
            COUNTERS
                .try_with(|counters| counters.suppressed.replace(true))
                .ok(),
            PhantomData,
        )
    }
}
impl Drop for Suppress {
    #[inline]
    fn drop(&mut self) {
        if let Some(previous) = self.0 {
            let _ = COUNTERS.try_with(|counters| counters.suppressed.set(previous));
        }
    }
}

#[inline]
fn record(update: impl FnOnce(&Counters)) {
    let _ = COUNTERS.try_with(|counters| {
        if counters.suppressed.get() {
            return;
        }
        if counters.recording.replace(true) {
            counters.incomplete.set(true);
            return;
        }
        // Every update below is bounded integer/Cell work and cannot allocate
        // or unwind. A defensive reentry reports incomplete, never recurses.
        update(counters);
        counters.recording.set(false);
    });
}

#[inline]
pub fn allocated(size: usize) {
    record(|c| {
        c.add(&c.allocation_calls, 1);
        c.add(&c.requested_bytes, size as u64);
    });
}
#[inline]
pub fn reallocated(old_size: usize, new_size: usize) {
    record(|c| {
        c.add(&c.reallocation_calls, 1);
        c.add(&c.requested_bytes, new_size as u64);
        c.add(&c.reallocated_old_bytes, old_size as u64);
    });
}
#[inline]
pub fn deallocated(size: usize) {
    record(|c| {
        c.add(&c.deallocation_calls, 1);
        c.add(&c.deallocated_bytes, size as u64);
    });
}
#[inline]
pub fn failed() {
    record(|c| c.add(&c.failed_allocations, 1));
}

/// Optional wrapper; the executable retains the allocator choice. The ast
/// library never installs a production global allocator.
pub struct Tracing<A>(pub A);
// Safety: delegate every layout, alignment, pointer and ownership unchanged.
// The post-call hooks cannot allocate, take a lock, panic or call user code.
unsafe impl<A: GlobalAlloc> GlobalAlloc for Tracing<A> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { self.0.alloc(layout) };
        if pointer.is_null() {
            failed();
        } else {
            allocated(layout.size());
        }
        pointer
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { self.0.alloc_zeroed(layout) };
        if pointer.is_null() {
            failed();
        } else {
            allocated(layout.size());
        }
        pointer
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let result = unsafe { self.0.realloc(pointer, layout, new_size) };
        if result.is_null() {
            failed();
        } else {
            reallocated(layout.size(), new_size);
        }
        result
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { self.0.dealloc(pointer, layout) };
        deallocated(layout.size());
    }
}

#[cfg(test)]
#[global_allocator]
static TEST_ALLOCATOR: Tracing<std::alloc::System> = Tracing(std::alloc::System);

