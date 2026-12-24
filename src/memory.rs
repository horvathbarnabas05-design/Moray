//! How much memory each page uses, as the engine and Windows report it.

use std::collections::{BTreeSet, HashMap};

use webview2_com::{
    GetProcessExtendedInfosCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment, ICoreWebView2Environment13, ICoreWebView2FrameInfo2,
        ICoreWebView2ProcessExtendedInfo, ICoreWebView2ProcessExtendedInfoCollection,
    },
};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2},
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    },
    core::{BOOL, Interface, Result},
};

pub struct Process {
    bytes: u64,
    /// The main frames of the tabs that have content here. Small sites can share a process.
    tabs: BTreeSet<u32>,
}

/// Calls `done` with every process of the engine, also those of other windows.
pub fn measure(
    environment: &ICoreWebView2Environment,
    done: impl FnOnce(Vec<Process>) + 'static,
) -> Result<()> {
    let handler = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |result, list| {
        result?;
        if let Some(list) = list {
            done(processes(&list)?);
        }
        Ok(())
    }));
    // SAFETY: the environment is alive and we are on its thread.
    unsafe { environment.cast::<ICoreWebView2Environment13>()?.GetProcessExtendedInfos(&handler) }
}

fn processes(list: &ICoreWebView2ProcessExtendedInfoCollection) -> Result<Vec<Process>> {
    let mut count = 0;
    // SAFETY: the out-pointer is a valid local and `list` holds a reference.
    unsafe { list.Count(&mut count)? };
    // SAFETY: as above; the index is below the count.
    (0..count).map(|index| process(&unsafe { list.GetValueAtIndex(index) }?)).collect()
}

fn process(info: &ICoreWebView2ProcessExtendedInfo) -> Result<Process> {
    let (mut id, mut tabs, mut more) = (0, BTreeSet::new(), BOOL::default());
    // SAFETY: the out-pointers are valid locals and every object holds a reference.
    unsafe {
        info.ProcessInfo()?.ProcessId(&mut id)?;
        let frames = info.AssociatedFrameInfos()?.GetIterator()?;
        frames.HasCurrent(&mut more)?;
        while more.as_bool() {
            let mut frame = frames.GetCurrent()?.cast::<ICoreWebView2FrameInfo2>()?;
            while let Ok(parent) = frame.ParentFrameInfo() {
                frame = parent.cast()?;
            }
            let mut main = 0;
            frame.FrameId(&mut main)?;
            tabs.insert(main);
            frames.MoveNext(&mut more)?;
        }
    }
    Ok(Process { bytes: private_bytes(id as u32), tabs })
}

/// What only this process uses, the number that Task Manager shows. 0 if it is gone.
// ponytail: also 0 before Windows 10 22H2, which cannot tell; use WorkingSetSize there if anyone asks.
pub fn private_bytes(process: u32) -> u64 {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of_val(&counters) as u32;
    // SAFETY: the pointer and the size describe `counters`, and the handle is closed once.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else { return 0 };
        let read = GetProcessMemoryInfo(handle, (&raw mut counters).cast(), size);
        let _ = CloseHandle(handle);
        if read.is_ok() { counters.PrivateWorkingSetSize as u64 } else { 0 }
    }
}

/// Bytes by main frame, where tabs of one process take equal parts, and the sum of all processes.
pub fn by_tab(processes: &[Process]) -> (HashMap<u32, u64>, u64) {
    let mut tabs = HashMap::new();
    for process in processes {
        for tab in &process.tabs {
            *tabs.entry(*tab).or_default() += process.bytes / process.tabs.len() as u64;
        }
    }
    (tabs, processes.iter().map(|process| process.bytes).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_gets_its_processes_and_its_part_of_shared_ones() {
        let process = |bytes, tabs: &[u32]| Process { bytes, tabs: tabs.iter().copied().collect() };
        let (tabs, all) = by_tab(&[process(100, &[1]), process(60, &[1, 2]), process(500, &[])]);
        assert_eq!((tabs[&1], tabs[&2], all), (130, 30, 660));
        assert!(private_bytes(std::process::id()) > 0);
    }
}
