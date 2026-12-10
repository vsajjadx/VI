//! Windows CPU scheduling for pipeline workers after the title is visible.

use std::mem::offset_of;

use windows_sys::Win32::System::SystemInformation::{
    CpuSetInformation, GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION,
    SYSTEM_CPU_SET_INFORMATION_0_0 as CpuSet,
};
use windows_sys::Win32::System::Threading::{
    GetActiveProcessorGroupCount, GetCurrentProcess, GetCurrentThread, GetProcessAffinityMask,
    GetProcessDefaultCpuSets, SetThreadSelectedCpuSets,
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

    /// Apply to a worker's own thread. An empty plan keeps Windows scheduling.
    pub(super) fn apply(&self) {
        if self.cpu_sets.is_empty() {
            return;
        }
        // SAFETY: the CPU-set IDs are from the OS, and the slice is alive for the call.
        let applied = unsafe {
            SetThreadSelectedCpuSets(
                GetCurrentThread(), self.cpu_sets.as_ptr(), self.cpu_sets.len() as u32,
            )
        };
        if applied == 0 {
            tracing::debug!("gameplay pipeline worker could not select efficiency CPUs");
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
}
