//! The native read of the Windows GPUs: one PDH query on its own thread, kept
//! open, and the adapters of D3DKMT.

use std::ptr::{null, null_mut};
use std::sync::{mpsc, Mutex};

use windows_sys::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo, D3DKMT_ADAPTERINFO,
    D3DKMT_ADAPTERTYPE, D3DKMT_CLOSEADAPTER, D3DKMT_DRIVER_DESCRIPTION, D3DKMT_ENUMADAPTERS2,
    D3DKMT_QUERYADAPTERINFO, D3DKMT_SEGMENTSIZEINFO, KMTQAITYPE_ADAPTERTYPE,
    KMTQAITYPE_DRIVER_DESCRIPTION, KMTQAITYPE_GETSEGMENTSIZE, KMTQUERYADAPTERINFOTYPE,
};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LUID};
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT, PDH_FMT_COUNTERVALUE_0,
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_FMT_LARGE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_MORE_DATA, PDH_NO_DATA,
};

use super::{Adapter, Counters, Luid};
use crate::gpu::Gpus;
use crate::{Known, Unknown};

const ENGINES: &str = r"\GPU Engine(*)\Utilization Percentage";
const MEMORY: &str = r"\GPU Adapter Memory(*)\Dedicated Usage";

type Reply = mpsc::SyncSender<Counters>;

/// The thread that owns the PDH query; `None` until the first read.
static THREAD: Mutex<Option<mpsc::Sender<Reply>>> = Mutex::new(None);

pub(in crate::gpu) fn read() -> Gpus {
    let counters = counters();
    Gpus {
        gpus: super::gpus(&counters, &adapters()),
        none_because: None,
    }
}

impl Counters {
    fn unknown(reason: Unknown) -> Self {
        Self {
            engines: Err(reason),
            memory: Err(reason),
        }
    }
}

/// One collection of the kept query, asked of its thread. It blocks while the
/// first read opens the query (about 0.5 s): the daemon calls it under the time
/// limit of a read that can block (ADR-0107 D5).
fn counters() -> Counters {
    let (reply, answer) = mpsc::sync_channel(1);
    if !ask(reply) {
        return Counters::unknown(Unknown::Failed);
    }
    answer
        .recv()
        .unwrap_or_else(|_| Counters::unknown(Unknown::Failed))
}

/// Sends `reply` to the query's thread, and starts the thread when there is none
/// or it has ended.
fn ask(reply: Reply) -> bool {
    let Ok(mut thread) = THREAD.lock() else {
        return false;
    };
    let reply = match thread.as_ref().map(|requests| requests.send(reply.clone())) {
        Some(Ok(())) => return true,
        Some(Err(_)) | None => reply,
    };
    let (requests, received) = mpsc::channel::<Reply>();
    let started = std::thread::Builder::new()
        .name("ralphy-machine-gpu".to_owned())
        .spawn(move || serve(&received));
    if started.is_err() || requests.send(reply).is_err() {
        return false;
    }
    *thread = Some(requests);
    true
}

fn serve(requests: &mpsc::Receiver<Reply>) {
    let mut query: Option<Query> = None;
    for reply in requests {
        // A caller that is gone needs no answer.
        if let Err(gone) = reply.send(collect(&mut query)) {
            drop(gone.0);
        }
    }
}

/// One collection of the kept query, which the first one opens. A query that
/// does not open is tried again at the next read.
fn collect(query: &mut Option<Query>) -> Counters {
    if let Some(open) = query {
        return open.collect();
    }
    match Query::open() {
        Ok(open) => query.insert(open).collect(),
        Err(reason) => Counters::unknown(reason),
    }
}

/// The kept PDH query and its two counters. PDH handles are raw pointers, so
/// this type is not `Send`: it is made, used and closed on the query's thread.
struct Query {
    handle: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
    collected: bool,
}

impl Query {
    #[expect(unsafe_code, reason = "FFI: PdhOpenQueryW")]
    fn open() -> Known<Self> {
        let mut query = null_mut();
        // SAFETY: a null data source is the live machine; `query` is a writable out pointer.
        let status = unsafe { PdhOpenQueryW(null(), 0, &raw mut query) };
        if status != ERROR_SUCCESS {
            return Err(Unknown::Failed);
        }
        // From here, dropping `opened` closes the query.
        let mut opened = Self {
            handle: query,
            engines: null_mut(),
            memory: null_mut(),
            collected: false,
        };
        opened.engines = opened.add(ENGINES)?;
        opened.memory = opened.add(MEMORY)?;
        Ok(opened)
    }

    #[expect(unsafe_code, reason = "FFI: PdhAddEnglishCounterW")]
    fn add(&self, path: &str) -> Known<PDH_HCOUNTER> {
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let mut counter = null_mut();
        // SAFETY: the query is open, `wide` is a null-terminated path that outlives
        // the call, and `counter` is a writable out pointer.
        let status =
            unsafe { PdhAddEnglishCounterW(self.handle, wide.as_ptr(), 0, &raw mut counter) };
        if status == ERROR_SUCCESS {
            Ok(counter)
        } else {
            Err(Unknown::Failed)
        }
    }

    /// A rate needs two collections: on the first one, each engine share is
    /// `TimedOut`, as no time has passed for it yet.
    #[expect(unsafe_code, reason = "FFI: PdhCollectQueryData")]
    fn collect(&mut self) -> Counters {
        // SAFETY: the query is open.
        let status = unsafe { PdhCollectQueryData(self.handle) };
        if status != ERROR_SUCCESS && status != PDH_NO_DATA {
            return Counters::unknown(Unknown::Failed);
        }
        let first = !std::mem::replace(&mut self.collected, true);
        Counters {
            engines: if first {
                Err(Unknown::TimedOut)
            } else {
                values(self.engines, PDH_FMT_DOUBLE, double)
            },
            memory: values(self.memory, PDH_FMT_LARGE, bytes),
        }
    }
}

impl Drop for Query {
    #[expect(unsafe_code, reason = "FFI: PdhCloseQuery")]
    fn drop(&mut self) {
        // SAFETY: the query is open, and nothing uses it after this.
        // A failed close of an open query is not an error a caller can act on.
        let status = unsafe { PdhCloseQuery(self.handle) };
        debug_assert!(status == ERROR_SUCCESS, "an open PDH query closes");
    }
}

#[expect(unsafe_code, reason = "a PDH value formatted as a double")]
fn double(value: PDH_FMT_COUNTERVALUE_0) -> Option<f64> {
    // SAFETY: the counter was formatted with PDH_FMT_DOUBLE.
    let share = unsafe { value.doubleValue };
    share.is_finite().then_some(share)
}

#[expect(unsafe_code, reason = "a PDH value formatted as a 64-bit integer")]
fn bytes(value: PDH_FMT_COUNTERVALUE_0) -> Option<u64> {
    // SAFETY: the counter was formatted with PDH_FMT_LARGE.
    u64::try_from(unsafe { value.largeValue }).ok()
}

/// The valid (instance name, value) pairs of a counter; an instance new since the
/// last collection has no rate yet and is left out.
fn values<T>(
    counter: PDH_HCOUNTER,
    format: PDH_FMT,
    value: fn(PDH_FMT_COUNTERVALUE_0) -> Option<T>,
) -> Known<Vec<(String, T)>> {
    let (items, count) = formatted(counter, format)?;
    let valid = [PDH_CSTATUS_VALID_DATA, PDH_CSTATUS_NEW_DATA];
    Ok(items
        .iter()
        .take(count)
        .filter(|item| valid.contains(&item.FmtValue.CStatus))
        .filter_map(|item| Some((wide(item.szName)?, value(item.FmtValue.Anonymous)?)))
        .collect())
}

/// The formatted array of a counter and its item count. The names point into the
/// same buffer, after the items, so they are read before it is dropped.
#[expect(unsafe_code, reason = "FFI: PdhGetFormattedCounterArrayW")]
fn formatted(
    counter: PDH_HCOUNTER,
    format: PDH_FMT,
) -> Known<(Vec<PDH_FMT_COUNTERVALUE_ITEM_W>, usize)> {
    let item = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    let mut buffer: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = Vec::new();
    // Instances may appear between the size call and the read: try a few times.
    for _ in 0..3 {
        let mut size = u32::try_from(buffer.len() * item).map_err(|_too_large| Unknown::Failed)?;
        let mut count = 0_u32;
        let items = if buffer.is_empty() {
            null_mut()
        } else {
            buffer.as_mut_ptr()
        };
        // SAFETY: `items` is null with a size of 0, or a writable buffer of `size` bytes.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(counter, format, &raw mut size, &raw mut count, items)
        };
        match status {
            ERROR_SUCCESS => {
                let count = usize::try_from(count).map_err(|_too_large| Unknown::Failed)?;
                let count = count.min(buffer.len());
                return Ok((buffer, count));
            }
            PDH_MORE_DATA => {
                let size = usize::try_from(size).map_err(|_too_large| Unknown::Failed)?;
                buffer = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); size.div_ceil(item)];
            }
            PDH_NO_DATA => return Ok((Vec::new(), 0)),
            _ => return Err(Unknown::Failed),
        }
    }
    Err(Unknown::Failed)
}

/// A null-terminated UTF-16 name.
#[expect(unsafe_code, reason = "a name PDH wrote into the buffer")]
fn wide(name: *const u16) -> Option<String> {
    if name.is_null() {
        return None;
    }
    let mut length = 0;
    // SAFETY: PDH ends each name with a 0 inside the buffer, which is still alive.
    while unsafe { name.add(length).read() } != 0 {
        length += 1;
    }
    // SAFETY: the `length` units before the 0 were just read.
    let units = unsafe { std::slice::from_raw_parts(name, length) };
    String::from_utf16(units).ok()
}

/// The adapters D3DKMT lists, with their name and dedicated memory.
fn adapters() -> Vec<Adapter> {
    listed()
        .into_iter()
        .map(|info| {
            let adapter = adapter(&info);
            close(info.hAdapter);
            adapter
        })
        .collect()
}

fn adapter(info: &D3DKMT_ADAPTERINFO) -> Adapter {
    let open = info.hAdapter;
    let description = query::<D3DKMT_DRIVER_DESCRIPTION>(open, KMTQAITYPE_DRIVER_DESCRIPTION);
    let sizes = query::<D3DKMT_SEGMENTSIZEINFO>(open, KMTQAITYPE_GETSEGMENTSIZE);
    Adapter {
        luid: luid(info.AdapterLuid),
        name: description
            .and_then(|text| name(&text.DriverDescription))
            .unwrap_or_default(),
        memory_total: sizes.map_or(Err(Unknown::Failed), |sizes| {
            Ok(sizes.DedicatedVideoMemorySize)
        }),
        software: query::<D3DKMT_ADAPTERTYPE>(open, KMTQAITYPE_ADAPTERTYPE)
            .is_some_and(is_software),
    }
}

/// The `SoftwareDevice` bit of `D3DKMT_ADAPTERTYPE` (d3dkmthk.h): the third.
#[expect(unsafe_code, reason = "the bits of a D3DKMT_ADAPTERTYPE union")]
fn is_software(kind: D3DKMT_ADAPTERTYPE) -> bool {
    // SAFETY: both members of the union are the same 32 bits.
    let bits = unsafe { kind.Anonymous.Value };
    bits & 1 << 2 != 0
}

fn luid(luid: LUID) -> Luid {
    let high = u64::from(luid.HighPart.cast_unsigned());
    Luid(high << 32 | u64::from(luid.LowPart))
}

fn name(units: &[u16]) -> Option<String> {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    let text = String::from_utf16(units.get(..end)?).ok()?;
    (!text.is_empty()).then_some(text)
}

#[expect(unsafe_code, reason = "FFI: D3DKMTEnumAdapters2")]
fn listed() -> Vec<D3DKMT_ADAPTERINFO> {
    let mut list = D3DKMT_ENUMADAPTERS2 {
        NumAdapters: 0,
        pAdapters: null_mut(),
    };
    // SAFETY: with no array, the call writes only the number of adapters.
    if unsafe { D3DKMTEnumAdapters2(&raw mut list) } < 0 {
        return Vec::new();
    }
    let length = usize::try_from(list.NumAdapters).unwrap_or(0);
    let mut infos = vec![D3DKMT_ADAPTERINFO::default(); length];
    list.pAdapters = infos.as_mut_ptr();
    // SAFETY: `pAdapters` holds `NumAdapters` writable entries.
    if unsafe { D3DKMTEnumAdapters2(&raw mut list) } < 0 {
        return Vec::new();
    }
    infos.truncate(usize::try_from(list.NumAdapters).unwrap_or(0));
    infos
}

/// One answer about an open adapter. `T` is the structure `kind` writes.
#[expect(unsafe_code, reason = "FFI: D3DKMTQueryAdapterInfo")]
fn query<T: Default>(adapter: u32, kind: KMTQUERYADAPTERINFOTYPE) -> Option<T> {
    let mut value = T::default();
    let mut info = D3DKMT_QUERYADAPTERINFO {
        hAdapter: adapter,
        Type: kind,
        pPrivateDriverData: (&raw mut value).cast(),
        PrivateDriverDataSize: u32::try_from(size_of::<T>()).ok()?,
    };
    // SAFETY: the adapter is open, and the data is a writable `T` of the given
    // size, the structure that `kind` writes.
    (unsafe { D3DKMTQueryAdapterInfo(&raw mut info) } >= 0).then_some(value)
}

#[expect(unsafe_code, reason = "FFI: D3DKMTCloseAdapter")]
fn close(adapter: u32) {
    let close = D3DKMT_CLOSEADAPTER { hAdapter: adapter };
    // SAFETY: D3DKMTEnumAdapters2 opened the adapter, and nothing uses it after this.
    // A failed close of an open adapter is not an error a caller can act on.
    let status = unsafe { D3DKMTCloseAdapter(&raw const close) };
    debug_assert!(status >= 0, "an open adapter closes");
}
