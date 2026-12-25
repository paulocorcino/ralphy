//! `host_processor_info`, `host_statistics64` and `sysctlbyname`: public Mach
//! and BSD calls a normal user may make.

use std::ffi::CStr;
use std::mem::MaybeUninit;
use std::sync::OnceLock;

use crate::parse::macos::{self, SwapUsage, VmStatistics};
use crate::{CpuSample, CpuTimes, Known, Machine, Memory, Unknown};

/// `CPU_STATE_MAX`: the ticks of one processor.
const STATES: usize = 4;

pub(crate) fn cpu() -> Known<CpuSample> {
    let cores = processor_times()?;
    let total = cores
        .iter()
        .fold(CpuTimes::default(), |sum, core| CpuTimes {
            busy: sum.busy.saturating_add(core.busy),
            total: sum.total.saturating_add(core.total),
        });
    Ok(CpuSample { total, cores })
}

pub(crate) fn memory() -> Known<Memory> {
    let swap = sysctl::<libc::xsw_usage>(c"vm.swapusage")?;
    macos::memory(
        vm_statistics()?,
        page_size()?,
        sysctl::<u64>(c"hw.memsize")?,
        SwapUsage {
            total: swap.xsu_total,
            used: swap.xsu_used,
        },
    )
}

pub(crate) fn describe() -> Machine {
    Machine {
        logical_cpus: sysctl_count(c"hw.logicalcpu"),
        memory_total: sysctl::<u64>(c"hw.memsize"),
    }
}

/// The name of the CPU and its number of physical cores.
pub(crate) fn processor() -> (Known<String>, Known<u32>) {
    let name = sysctl_text(c"machdep.cpu.brand_string");
    (name, sysctl_count(c"hw.physicalcpu"))
}

fn sysctl_count(name: &CStr) -> Known<u32> {
    u32::try_from(sysctl::<i32>(name)?)
        .ok()
        .filter(|count| *count > 0)
        .ok_or(Unknown::Failed)
}

/// The host port, asked for once: each `mach_host_self` adds a reference.
#[expect(unsafe_code, reason = "FFI: mach_host_self")]
#[expect(
    deprecated,
    reason = "libc points to the mach2 crate, which Ralphy does not use"
)]
fn host() -> libc::mach_port_t {
    static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
    // SAFETY: the call takes no argument and touches no memory.
    *HOST.get_or_init(|| unsafe { libc::mach_host_self() })
}

#[expect(unsafe_code, reason = "FFI: host_processor_info and vm_deallocate")]
#[expect(
    deprecated,
    reason = "libc points to the mach2 crate, which Ralphy does not use"
)]
fn processor_times() -> Known<Vec<CpuTimes>> {
    let mut processors: libc::natural_t = 0;
    let mut info: libc::processor_info_array_t = std::ptr::null_mut();
    let mut info_count: libc::mach_msg_type_number_t = 0;
    // SAFETY: the three out pointers are valid and writable.
    let status = unsafe {
        libc::host_processor_info(
            host(),
            libc::PROCESSOR_CPU_LOAD_INFO,
            &raw mut processors,
            &raw mut info,
            &raw mut info_count,
        )
    };
    if status != libc::KERN_SUCCESS || info.is_null() {
        return Err(Unknown::Failed);
    }
    let len = usize::try_from(info_count).unwrap_or(0);
    // SAFETY: on success the kernel returns `info_count` integers at `info`.
    let ticks = unsafe { std::slice::from_raw_parts(info, len) }.to_vec();
    // SAFETY: `info` and its size in bytes are what the call returned, freed once.
    unsafe {
        libc::vm_deallocate(
            libc::mach_task_self(),
            info.addr(),
            len * size_of::<libc::integer_t>(),
        );
    }
    if usize::try_from(processors).ok() != Some(len / STATES) {
        return Err(Unknown::Failed);
    }
    let (cores, _) = ticks.as_chunks::<STATES>();
    Ok(cores
        .iter()
        .map(|core| macos::cpu_times(core.map(i32::cast_unsigned)))
        .collect())
}

#[expect(unsafe_code, reason = "FFI: host_statistics64")]
fn vm_statistics() -> Known<VmStatistics> {
    let mut vm = MaybeUninit::<libc::vm_statistics64>::zeroed();
    let mut count = libc::HOST_VM_INFO64_COUNT;
    // SAFETY: `vm` holds `count` integers, the count passed.
    let status = unsafe {
        libc::host_statistics64(
            host(),
            libc::HOST_VM_INFO64,
            vm.as_mut_ptr().cast(),
            &raw mut count,
        )
    };
    if status != libc::KERN_SUCCESS {
        return Err(Unknown::Failed);
    }
    // SAFETY: the struct is only integers, so zeroed is valid; the kernel
    // wrote the fields it has.
    let vm = unsafe { vm.assume_init() };
    Ok(VmStatistics {
        internal_pages: u64::from(vm.internal_page_count),
        purgeable_pages: u64::from(vm.purgeable_count),
        wired_pages: u64::from(vm.wire_count),
        compressor_pages: u64::from(vm.compressor_page_count),
    })
}

#[expect(unsafe_code, reason = "FFI: the vm_page_size static of libSystem")]
fn page_size() -> Known<u64> {
    // SAFETY: libSystem sets `vm_page_size` before `main` and never writes it again.
    let size = unsafe { libc::vm_page_size };
    u64::try_from(size)
        .ok()
        .filter(|size| *size > 0)
        .ok_or(Unknown::Failed)
}

/// The value of a `sysctl` whose type is the plain C value `T`.
#[expect(unsafe_code, reason = "FFI: sysctlbyname")]
fn sysctl<T: Copy>(name: &CStr) -> Known<T> {
    let mut value = MaybeUninit::<T>::zeroed();
    let mut len = size_of::<T>();
    // SAFETY: `value` holds `len` writable bytes, the size passed; no new value is set.
    let status = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            value.as_mut_ptr().cast(),
            &raw mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return Err(errno_reason());
    }
    if len != size_of::<T>() {
        return Err(Unknown::Failed);
    }
    // SAFETY: the kernel wrote all the bytes of `T`, a plain C value.
    Ok(unsafe { value.assume_init() })
}

/// The value of a `sysctl` whose type is a text of at most 255 bytes.
#[expect(unsafe_code, reason = "FFI: sysctlbyname")]
fn sysctl_text(name: &CStr) -> Known<String> {
    let mut text = [0u8; 256];
    let mut len = text.len();
    // SAFETY: `text` holds `len` writable bytes, the size passed; no new value is set.
    let status = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            text.as_mut_ptr().cast(),
            &raw mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return Err(errno_reason());
    }
    let text = CStr::from_bytes_until_nul(&text)
        .ok()
        .ok_or(Unknown::Failed)?;
    Ok(text.to_string_lossy().into_owned())
}

fn errno_reason() -> Unknown {
    let code = std::io::Error::last_os_error().raw_os_error();
    if code == Some(libc::EPERM) || code == Some(libc::EACCES) {
        Unknown::NotAllowed
    } else if code == Some(libc::ENOENT) {
        Unknown::NotSupported
    } else {
        Unknown::Failed
    }
}
