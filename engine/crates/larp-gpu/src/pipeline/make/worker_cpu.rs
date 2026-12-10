//! Windows CPU scheduling for pipeline workers after the title is visible.

use std::mem::offset_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
use windows_sys::Win32::System::SystemInformation::{
    CpuSetInformation, GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION,
    SYSTEM_CPU_SET_INFORMATION_0_0 as CpuSet,
};
use windows_sys::Win32::System::Threading::{
    GetActiveProcessorGroupCount, GetCurrentProcess, GetCurrentThread, GetProcessAffinityMask,
    GetProcessDefaultCpuSets, SetThreadPriority, SetThreadSelectedCpuSets, THREAD_PRIORITY_NORMAL,
};

pub(super) struct BackgroundPlan {
    pub(super) slots: usize,
    cpu_sets: Vec<u32>,
}

impl BackgroundPlan {
    pub(super) fn detect(logical: usize) -> Self {
        let cpu_sets = process_cpu_sets().unwrap_or_default();
        let slots = background_slots(logical, cpu_sets.len());
        tracing::info!(slots, efficiency_cpu_sets = cpu_sets.len(), "gameplay pipeline worker plan");
        Self { slots, cpu_sets }
    }

    /// Apply to a worker's own thread or return it to the process default.
    pub(super) fn apply(&self, background: bool) {
        if self.cpu_sets.is_empty() {
            return;
        }
        let sets = if background { &self.cpu_sets[..] } else { &[] };
        // SAFETY: this pseudo-handle is used only on the current thread.
        if !select_cpu_sets(unsafe { GetCurrentThread() }, sets) {
            tracing::debug!("gameplay pipeline worker could not select efficiency CPUs");
        }
    }
}

fn select_cpu_sets(thread: HANDLE, sets: &[u32]) -> bool {
    let ids = if sets.is_empty() { std::ptr::null() } else { sets.as_ptr() };
    // SAFETY: the caller holds a valid thread handle and the slice lives through the call.
    // A null list returns the thread to the process's default CPU eligibility.
    unsafe { SetThreadSelectedCpuSets(thread, ids, sets.len() as u32) != 0 }
}

/// A real handle, usable by a recorder on another thread. Only registrations
/// for the exact pending PSO may temporarily lift this worker to normal.
pub(super) struct WorkerThread {
    handle: OwnedHandle,
    restore: AtomicBool,
}

impl WorkerThread {
    pub(super) fn current() -> Option<Arc<Self>> {
        let mut handle = std::ptr::null_mut();
        // SAFETY: duplicate the pseudo-handle into an owned, non-inheritable handle.
        let duplicated = unsafe {
            let process = GetCurrentProcess();
            DuplicateHandle(process, GetCurrentThread(), process, &mut handle, 0, 0, DUPLICATE_SAME_ACCESS)
        };
        if duplicated == 0 {
            tracing::debug!("gameplay pipeline worker could not duplicate its thread handle");
            return None;
        }
        // SAFETY: DuplicateHandle succeeded and ownership of the handle is transferred.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        Some(Arc::new(Self { handle, restore: AtomicBool::new(false) }))
    }

    fn inherit_requester_priority(&self) -> bool {
        let thread = self.handle.as_raw_handle();
        self.restore.store(true, Ordering::Release);
        let eligible = select_cpu_sets(thread, &[]);
        // SAFETY: the owned handle is live and confers normal thread scheduling rights.
        let priority = unsafe { SetThreadPriority(thread, THREAD_PRIORITY_NORMAL) != 0 };
        if !eligible || !priority {
            tracing::debug!(eligible, priority, "gameplay pipeline worker could not fully inherit normal scheduling");
        }
        eligible && priority
    }

    pub(super) fn take_restore(&self) -> bool {
        self.restore.swap(false, Ordering::AcqRel)
    }
}

/// Waiters and worker registration share a lock. A wait can arrive before an
/// anticipated job starts, and several waits still raise its worker just once.
#[derive(Default)]
pub(super) struct JobPriority {
    requested: bool,
    worker: Option<Arc<WorkerThread>>,
    pub(super) inherited: bool,
}

impl JobPriority {
    pub(super) fn request(&mut self) {
        if self.requested {
            return;
        }
        self.requested = true;
        if let Some(worker) = &self.worker {
            self.inherited = worker.inherit_requester_priority();
        }
    }

    pub(super) fn started(&mut self, worker: &Arc<WorkerThread>) {
        self.worker = Some(Arc::clone(worker));
        if self.requested {
            self.inherited = worker.inherit_requester_priority();
        }
    }

    pub(super) fn finished(&mut self, worker: &Arc<WorkerThread>) {
        // A warmed job can be requeued before its former worker returns.
        if self.worker.as_ref().is_some_and(|current| Arc::ptr_eq(current, worker)) {
            self.worker = None;
        }
    }
}

fn background_slots(logical: usize, efficient_cores: usize) -> usize {
    let spare = (logical / 4).clamp(1, 4);
    if efficient_cores == 0 { spare } else { spare.min(efficient_cores) }
}

fn process_cpu_sets() -> Option<Vec<u32>> {
    // SAFETY: a process pseudo-handle and live writable output values for the OS queries.
    unsafe {
        let process = GetCurrentProcess();
        let mut defaults = 0;
        let mut affinity = 0;
        let mut system_affinity = 0;
        // A single mask is sufficient only in group 0. Keep any process CPU-set assignment.
        if GetActiveProcessorGroupCount() != 1
            || GetProcessDefaultCpuSets(process, std::ptr::null_mut(), 0, &mut defaults) == 0
            || defaults != 0
            || GetProcessAffinityMask(process, &mut affinity, &mut system_affinity) == 0
            || affinity == 0
        {
            return None;
        }

        let mut required = 0;
        GetSystemCpuSetInformation(std::ptr::null_mut(), 0, &mut required, process, 0);
        if required == 0 {
            return None;
        }
        let mut buffer = vec![0u64; (required as usize).div_ceil(size_of::<u64>())];
        let mut written = 0;
        if GetSystemCpuSetInformation(buffer.as_mut_ptr().cast(), required, &mut written, process, 0) == 0
            || written > required
        {
            return None;
        }
        let bytes = std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), written as usize);
        select_efficiency_cpu_sets(bytes, affinity)
    }
}

fn select_efficiency_cpu_sets(mut bytes: &[u8], affinity: usize) -> Option<Vec<u32>> {
    const HEADER_SIZE: usize = offset_of!(SYSTEM_CPU_SET_INFORMATION, Anonymous);
    let mut eligible = Vec::new();
    while !bytes.is_empty() {
        let size = u32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
        if size < HEADER_SIZE {
            return None;
        }
        let (record, rest) = bytes.split_at_checked(size)?;
        bytes = rest;
        let kind = i32::from_ne_bytes(record.get(4..8)?.try_into().ok()?);
        if kind != CpuSetInformation {
            continue;
        }
        let fields = record.get(HEADER_SIZE..HEADER_SIZE + size_of::<CpuSet>())?;
        // SAFETY: this is a complete CPU-set record. Its fields are integers or integer unions.
        let cpu = unsafe { fields.as_ptr().cast::<CpuSet>().read_unaligned() };
        if cpu_is_available(&cpu, affinity) {
            eligible.push(cpu);
        }
    }
    Some(efficiency_ids(eligible))
}

fn cpu_is_available(cpu: &CpuSet, affinity: usize) -> bool {
    const ALLOCATED: u8 = 1 << 1;
    const ALLOCATED_TO_TARGET_PROCESS: u8 = 1 << 2;
    const REALTIME: u8 = 1 << 3;
    // SAFETY: AllFlags views the byte returned by GetSystemCpuSetInformation.
    let flags = unsafe { cpu.Anonymous1.AllFlags };
    let bit = 1usize.checked_shl(u32::from(cpu.LogicalProcessorIndex)).unwrap_or(0);
    // Parking is transient. A CPU-set preference still lets Windows manage core parking.
    cpu.Group == 0
        && affinity & bit != 0
        && flags & REALTIME == 0
        && (flags & ALLOCATED == 0 || flags & ALLOCATED_TO_TARGET_PROCESS != 0)
}

fn efficiency_ids(mut eligible: Vec<CpuSet>) -> Vec<u32> {
    let Some(lowest) = eligible.iter().map(|cpu| cpu.EfficiencyClass).min() else {
        return Vec::new();
    };
    if eligible.iter().all(|cpu| cpu.EfficiencyClass == lowest) {
        return Vec::new();
    }
    eligible.retain(|cpu| cpu.EfficiencyClass == lowest);
    // Use one logical CPU per physical efficiency core, including on CPUs with SMT.
    eligible.sort_unstable_by_key(|cpu| (cpu.CoreIndex, cpu.Id));
    eligible.dedup_by_key(|cpu| cpu.CoreIndex);
    eligible.into_iter().map(|cpu| cpu.Id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpu(id: u32, logical: u8, core: u8, class: u8, flags: u8) -> CpuSet {
        let mut cpu = CpuSet {
            Id: id,
            LogicalProcessorIndex: logical,
            CoreIndex: core,
            EfficiencyClass: class,
            ..CpuSet::default()
        };
        cpu.Anonymous1.AllFlags = flags;
        cpu
    }

    #[test]
    fn selects_only_the_lowest_class_with_one_logical_cpu_per_core() {
        assert_eq!(efficiency_ids(vec![
            cpu(10, 0, 0, 2, 0), cpu(14, 4, 2, 1, 0), cpu(15, 5, 3, 0, 0),
            cpu(12, 2, 1, 0, 0), cpu(13, 3, 1, 0, 0),
        ]), vec![12, 15]);
        assert!(efficiency_ids(vec![cpu(12, 2, 1, 0, 0), cpu(13, 3, 2, 0, 0)]).is_empty());
    }

    #[test]
    fn respects_the_process_mask_and_system_cpu_reservations() {
        let mask = 1 << 2;
        assert!(cpu_is_available(&cpu(256, 2, 0, 0, 0), mask));
        assert!(!cpu_is_available(&cpu(256, 3, 0, 0, 0), mask));
        assert!(cpu_is_available(&cpu(256, 2, 0, 0, 1), mask));
        assert!(!cpu_is_available(&cpu(256, 2, 0, 0, 2), mask));
        assert!(!cpu_is_available(&cpu(256, 2, 0, 0, 8), mask));
        assert!(cpu_is_available(&cpu(256, 2, 0, 0, 6), mask));
    }

    #[test]
    fn keeps_background_admission_bounded_without_starving_small_cpus() {
        assert_eq!(background_slots(1, 0), 1);
        assert_eq!(background_slots(8, 0), 2);
        assert_eq!(background_slots(20, 2), 2);
        assert_eq!(background_slots(20, 4), 4);
        assert_eq!(background_slots(64, 16), 4);
    }

    #[test]
    fn required_wait_promotes_only_its_registered_worker_and_records_restoration() {
        use std::{sync::mpsc::channel, time::Duration};
        use windows_sys::Win32::System::Threading::{GetThreadPriority, GetThreadSelectedCpuSets, THREAD_PRIORITY_BELOW_NORMAL};
        let (send_worker, receive_worker) = channel();
        let (commands, worker_commands) = channel::<()>();
        let thread = std::thread::spawn(move || {
            let worker = WorkerThread::current().expect("own worker thread handle");
            let plan = BackgroundPlan::detect(std::thread::available_parallelism().map_or(1, |n| n.get()));
            for _ in 0..2 {
                plan.apply(true);
                // SAFETY: this test only changes its private worker's scheduling.
                assert_ne!(unsafe { SetThreadPriority(worker.handle.as_raw_handle(), THREAD_PRIORITY_BELOW_NORMAL) }, 0);
                send_worker.send((Arc::clone(&worker), plan.cpu_sets.len() as u32)).unwrap();
                worker_commands.recv_timeout(Duration::from_secs(5)).unwrap();
            }
        });
        let (worker, planned_sets) = receive_worker.recv_timeout(Duration::from_secs(5)).unwrap();
        let handle = worker.handle.as_raw_handle();
        // SAFETY: the test holds the live worker's owned thread handle.
        let actual_priority = || unsafe { GetThreadPriority(handle) };
        let selected_sets = || {
            let mut count = 0;
            // SAFETY: querying the needed size with no output buffer is supported.
            unsafe { GetThreadSelectedCpuSets(handle, std::ptr::null_mut(), 0, &mut count) };
            count
        };
        let mut anticipated = JobPriority::default();
        anticipated.started(&worker);
        assert_eq!(actual_priority(), THREAD_PRIORITY_BELOW_NORMAL);
        assert_eq!(selected_sets(), planned_sets);
        anticipated.request();
        assert!(anticipated.inherited);
        assert_eq!(actual_priority(), THREAD_PRIORITY_NORMAL);
        assert_eq!(selected_sets(), 0);
        assert!(worker.take_restore());
        anticipated.finished(&worker);
        commands.send(()).unwrap();
        let (_, restored_sets) = receive_worker.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(actual_priority(), THREAD_PRIORITY_BELOW_NORMAL);
        assert_eq!(selected_sets(), restored_sets);

        let mut requested = JobPriority::default();
        requested.request();
        assert_eq!(actual_priority(), THREAD_PRIORITY_BELOW_NORMAL);
        requested.started(&worker);
        assert!(requested.inherited);
        assert_eq!(actual_priority(), THREAD_PRIORITY_NORMAL);
        assert_eq!(selected_sets(), 0);
        assert!(worker.take_restore());
        requested.request();
        assert!(!worker.take_restore()); // Another waiter cannot reapply inheritance.
        requested.finished(&worker);

        commands.send(()).unwrap();
        thread.join().unwrap();
    }
}
