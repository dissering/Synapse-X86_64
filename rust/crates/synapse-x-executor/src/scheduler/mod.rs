                                                                           
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicUsize, Ordering};

use elixir_win::types::{MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS};
use guest::exec::{find_script_context, ready_snapshot};
use guest::memory::{query_region, read_ptr_or, read_raw, write_ptr};
use guest::Guest;

const JOB_VTABLE_RVA: usize = 0x704_58D0;
const JOB_STEP_RVA: usize = 0x258_A5FE;
const STEP_SLOT: usize = 9;
const JOB_CONTEXT: usize = 0x1B0;
                                                                  
                                                                        
const CONTEXT_JOB: usize = 0xC40;
const MEM_PRIVATE: u32 = 0x20000;
const JOB_SCAN_CHUNK: usize = 1024 * 1024;
const USER_SCAN_START: usize = 0x10000;
const USER_SCAN_END: usize = 0x7fff_0000_0000;

type ResultPair = (bool, String);
type Job = Box<dyn FnOnce() -> ResultPair + Send>;
struct Pending { run: Job, reply: mpsc::SyncSender<ResultPair> }
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
static HOOKED_JOB: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_STEP: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_VTABLE: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_CALLBACKS: AtomicUsize = AtomicUsize::new(0);
static HOOK_FS_BEFORE: AtomicUsize = AtomicUsize::new(0);
static HOOK_FS_AFTER: AtomicUsize = AtomicUsize::new(0);
static HOOK_VTABLE: OnceLock<Box<[usize; 10]>> = OnceLock::new();

unsafe extern "sysv64" fn step_hook(job: usize, stats: usize) -> i32 {
    ACTIVE_CALLBACKS.fetch_add(1, Ordering::AcqRel);
    let before: usize;
    unsafe { core::arch::asm!("rdfsbase {}", out(reg) before, options(nostack, preserves_flags)); }
    HOOK_FS_BEFORE.store(before, Ordering::Release);
    let original = ORIGINAL_STEP.load(Ordering::Acquire);
    let result = if original != 0 {
        let step: unsafe extern "sysv64" fn(usize, usize) -> i32 = unsafe { std::mem::transmute(original) };
        unsafe { step(job, stats) }
    } else { 0 };
    let after: usize;
    unsafe { core::arch::asm!("rdfsbase {}", out(reg) after, options(nostack, preserves_flags)); }
    HOOK_FS_AFTER.store(after, Ordering::Release);
    if job == HOOKED_JOB.load(Ordering::Acquire) {
        let pending = PENDING.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(pending) = pending {
            let prior_guest_fs = guest::exec::swap_scheduler_guest_fs(after);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(pending.run))
                .unwrap_or_else(|_| (false, "VM dispatch panicked".to_string()));
            guest::exec::swap_scheduler_guest_fs(prior_guest_fs);
            let _ = pending.reply.send(outcome);
        }
    }
    ACTIVE_CALLBACKS.fetch_sub(1, Ordering::AcqRel);
    result
}

fn context_job(image: usize, context: usize) -> Option<usize> {
    let candidate = read_ptr_or(context + CONTEXT_JOB, 0);
    if candidate == 0
        || read_ptr_or(candidate, 0) != image + JOB_VTABLE_RVA
        || read_ptr_or(candidate + JOB_CONTEXT, 0) != context
        || read_ptr_or(image + JOB_VTABLE_RVA + STEP_SLOT * 8, 0) != image + JOB_STEP_RVA
        || read_ptr_or(context + CONTEXT_JOB, 0) != candidate
    {
        None
    } else {
        Some(candidate)
    }
}

fn find_job(image: usize, context: usize) -> Result<usize, String> {
    let started = Instant::now();
    if let Some(job) = context_job(image, context) {
        crate::logging::trace::info(&format!("scheduler job direct lookup completed in {} ms", started.elapsed().as_millis()));
        return Ok(job);
    }
                                                                            
                                                                         
    let needle = (image + JOB_VTABLE_RVA).to_le_bytes();
    let mut buffer = vec![0u8; JOB_SCAN_CHUNK];
    let mut address = USER_SCAN_START;
    let mut found = 0usize;
    while address < USER_SCAN_END {
        let Some(region) = query_region(address) else { break };
        let base = region.base_address as usize;
        let next = base.saturating_add(region.region_size);
        if next <= address { break; }
        if region.state == MEM_COMMIT && region.region_type == MEM_PRIVATE
            && region.protect & (PAGE_NOACCESS | PAGE_GUARD) == 0 {
            let mut chunk = base;
            while chunk < next {
                let size = (next - chunk).min(buffer.len());
                if read_raw(chunk, &mut buffer[..size]) {
                    for (i, word) in buffer[..size].chunks_exact(8).enumerate() {
                        if word == needle {
                            let candidate = chunk + i * 8;
                            if read_ptr_or(candidate + JOB_CONTEXT, 0) == context {
                                if found != 0 { return Err("multiple script jobs match the active context".into()); }
                                found = candidate;
                            }
                        }
                    }
                }
                chunk += size;
            }
        }
        address = next;
    }
    crate::logging::trace::info(&format!("scheduler job fallback scan completed in {} ms", started.elapsed().as_millis()));
    if found == 0 { Err("matching script job not found".into()) } else { Ok(found) }
}

fn install() -> Result<(), String> {
                                                                         
                                                                           
                                                                            
    let image = ready_snapshot()?.image_base;
    let mut guest = Guest::new();
    if !guest.attach_at(image) {
        return Err("guest image or DataModel unavailable for scheduler dispatch".into());
    }
    let context = find_script_context(&guest, guest.data_model())
        .ok_or("active ScriptContext unavailable")?;
    let current = HOOKED_JOB.load(Ordering::Acquire);
    if current != 0 {
        let hook = HOOK_VTABLE.get().map(|table| table.as_ptr() as usize).unwrap_or(0);
        if read_ptr_or(current, 0) == hook && read_ptr_or(current + JOB_CONTEXT, 0) == context {
            return Ok(());
        }
        if !uninstall() { return Err("old VM callback is still active".into()); }
    }
    let job = find_job(image, context)?;
    let vtable = read_ptr_or(job, 0);
    if vtable != image + JOB_VTABLE_RVA { return Err("script job vtable changed".into()); }
    let step = read_ptr_or(vtable + STEP_SLOT * 8, 0);
    if step != image + JOB_STEP_RVA { return Err("script job step callback changed".into()); }
    let table = HOOK_VTABLE.get_or_init(|| {
        let mut entries = [0usize; 10];
        for (i, entry) in entries.iter_mut().enumerate() { *entry = read_ptr_or(vtable + i * 8, 0); }
        entries[STEP_SLOT] = step_hook as *const () as usize;
        Box::new(entries)
    });
    ORIGINAL_STEP.store(step, Ordering::Release);
    ORIGINAL_VTABLE.store(vtable, Ordering::Release);
    HOOKED_JOB.store(job, Ordering::Release);
    if !write_ptr(job, table.as_ptr() as usize) {
        HOOKED_JOB.store(0, Ordering::Release);
        return Err("could not install script job dispatch".into());
    }
    Ok(())
}

pub fn submit(run: impl FnOnce() -> ResultPair + Send + 'static) -> Result<ResultPair, String> {
    install()?;
    dispatch(run)
}

fn dispatch(run: impl FnOnce() -> ResultPair + Send + 'static) -> Result<ResultPair, String> {
    let (tx, rx) = mpsc::sync_channel(1);
    {
        let mut slot = PENDING.lock().unwrap_or_else(|p| p.into_inner());
        if slot.is_some() { return Err("guest dispatch already pending".into()); }
        if HOOKED_JOB.load(Ordering::Acquire) == 0 {
            return Err("VM scheduler stopped before dispatch".into());
        }
        *slot = Some(Pending { run: Box::new(run), reply: tx });
    }
    let result = rx.recv().map_err(|_| "VM scheduler reply channel closed".to_string());
    let (before, after) = (HOOK_FS_BEFORE.load(Ordering::Acquire), HOOK_FS_AFTER.load(Ordering::Acquire));
    if before != after {
        crate::logging::trace::info(&format!("job FS before={before:#x} after={after:#x}"));
    }
    result
}

pub fn uninstall() -> bool {
    let job = HOOKED_JOB.swap(0, Ordering::AcqRel);
    if let Some(pending) = PENDING.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = pending.reply.send((false, "VM scheduler stopped before dispatch".into()));
    }
    if job != 0 {
        let original = ORIGINAL_VTABLE.load(Ordering::Acquire);
        let hook = HOOK_VTABLE.get().map(|table| table.as_ptr() as usize).unwrap_or(0);
        if read_ptr_or(job, 0) == hook { let _ = write_ptr(job, original); }
    }
    for _ in 0..200 {
        if ACTIVE_CALLBACKS.load(Ordering::Acquire) == 0 { return true; }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[cfg(test)]
mod latency {
    use super::*;
    use std::hint::black_box;
    use std::time::Instant;

    /// Stand-in for a live script job: the benchmark exercises the real
    /// dispatch handoff and step_hook bookkeeping without a guest process.
    const FAKE_JOB: usize = 0x1000_2000;
    const ITERATIONS: usize = 100;

    #[test]
    #[ignore = "latency benchmark; requires no guest; run with --ignored --nocapture"]
    fn latency_dispatch_handoff() {
        let log = std::env::temp_dir().join("synx-latency-dispatch.log");
        std::env::set_var("ELIXIR_EXEC_LOG", &log);
        crate::logging::trace::init("latency benchmark");
        HOOKED_JOB.store(FAKE_JOB, Ordering::Release);
        let (go_tx, go_rx) = mpsc::channel::<()>();
        let helper = std::thread::spawn(move || {
            while go_rx.recv().is_ok() {
                loop {
                    if PENDING.lock().unwrap_or_else(|p| p.into_inner()).is_some() { break; }
                    std::hint::spin_loop();
                }
                unsafe { step_hook(FAKE_JOB, 0) };
            }
        });
        for _ in 0..10 {
            go_tx.send(()).unwrap();
            dispatch(|| (true, String::new())).expect("warm dispatch");
        }
        let mut samples = Vec::with_capacity(ITERATIONS);
        for _ in 0..ITERATIONS {
            go_tx.send(()).unwrap();
            let started = Instant::now();
            let result = dispatch(|| (true, String::new()));
            samples.push(started.elapsed().as_nanos());
            assert!(result.expect("dispatch").0);
        }
        drop(go_tx);
        helper.join().expect("helper thread");
        HOOKED_JOB.store(0, Ordering::Release);
        samples.sort_unstable();
        println!(
            "dispatch_handoff median_us={:.2} min_us={:.2} p90_us={:.2}",
            samples[ITERATIONS / 2] as f64 / 1000.0,
            samples[0] as f64 / 1000.0,
            samples[ITERATIONS * 9 / 10] as f64 / 1000.0,
        );
        black_box(samples.len());
    }
}
