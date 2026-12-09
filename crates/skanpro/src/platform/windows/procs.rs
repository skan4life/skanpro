//! What each of the engine's processes is for and what it costs, for the
//! task manager page.
//!
//! The engine lists its processes with the frames each one serves
//! (`ICoreWebView2Environment13::GetProcessExtendedInfos`, WebView2 runtime
//! 114 and later). A frame inside a page is followed up to the page's main
//! frame, whose id is the one a view reports (`ICoreWebView2_20::FrameId`),
//! so a frame of another site, which runs in a process of its own, counts
//! for the tab it is in. The system measures each process: the private
//! working set (Task Manager's "Memory") and the processor time so far.

use crate::tasks::{Kind, ProcessUse};
use webview2_com::GetProcessExtendedInfosCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Environment, ICoreWebView2Environment13, ICoreWebView2FrameInfo, ICoreWebView2FrameInfo2, ICoreWebView2ProcessExtendedInfoCollection,
    ICoreWebView2_20, COREWEBVIEW2_PROCESS_KIND, COREWEBVIEW2_PROCESS_KIND_BROWSER, COREWEBVIEW2_PROCESS_KIND_GPU, COREWEBVIEW2_PROCESS_KIND_RENDERER,
    COREWEBVIEW2_PROCESS_KIND_UTILITY,
};
use windows::core::{Interface, BOOL};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetProcessTimes, OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};
use wry::{WebView, WebViewExtWindows};

/// Waits, at most `most`, for the engine's main process `pid` to end, while
/// this thread goes on answering its messages: the views that have just
/// been closed may still have a word for it on their way out (D-140). True
/// if it ended. A quit message that comes meanwhile is put back.
pub fn wait_for_engine(pid: u32, most: std::time::Duration) -> bool {
    use windows::Win32::Foundation::{WAIT_EVENT, WAIT_OBJECT_0};
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, PostQuitMessage, TranslateMessage, MSG, PM_REMOVE, QS_ALLINPUT, WM_QUIT};
    let until = std::time::Instant::now() + most;
    let mut quit = None;
    // SAFETY: the handle is ours to close, and closed; the messages are
    // this thread's own.
    let ended = unsafe {
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return true };
        let ended = loop {
            let left = u32::try_from(until.saturating_duration_since(std::time::Instant::now()).as_millis()).unwrap_or(u32::MAX);
            let woke = MsgWaitForMultipleObjects(Some(&[process]), false, left, QS_ALLINPUT);
            if woke == WAIT_OBJECT_0 {
                break true;
            }
            if woke != WAIT_EVENT(WAIT_OBJECT_0.0 + 1) || std::time::Instant::now() >= until {
                break false;
            }
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    quit = Some(message.wParam.0 as i32);
                    continue;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        };
        let _ = CloseHandle(process);
        ended
    };
    if let Some(code) = quit {
        unsafe { PostQuitMessage(code) };
    }
    ended
}

/// The process that started `pid`, as the system remembers it (for the
/// trace: Windows' Task Manager puts the engine under SKANPro only if
/// SKANPro is its parent and still runs).
pub fn parent_of(pid: u32) -> Option<u32> {
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    // SAFETY: a snapshot of ours, read with a buffer of the size it asks
    // for, and closed.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            if entry.th32ProcessID == pid {
                found = Some(entry.th32ParentProcessID);
                break;
            }
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

/// Waits, at most `most`, for the process `pid` to end (D-078). One that
/// cannot be opened has ended already.
pub fn wait_for_exit(pid: u32, most: std::time::Duration) {
    // SAFETY: the handle is ours to close, and closed.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return };
        let _ = WaitForSingleObject(process, u32::try_from(most.as_millis()).unwrap_or(u32::MAX));
        let _ = CloseHandle(process);
    }
}

/// The id of the view's main frame, as the engine's process list names it.
pub fn main_frame_id(webview: &WebView) -> Option<u32> {
    unsafe {
        let core = webview.controller().CoreWebView2().ok()?.cast::<ICoreWebView2_20>().ok()?;
        let mut id = 0;
        core.FrameId(&mut id).ok()?;
        Some(id)
    }
}

/// Ask the engine for its processes; `done` gets them, with SKANPro's own
/// process first, on this thread once the engine answers. Without an
/// engine (or one too old to say), `done` gets SKANPro's process alone.
pub fn processes(environment: Option<&ICoreWebView2Environment>, done: Box<dyn FnOnce(Vec<ProcessUse>)>) {
    let own = unsafe { measure(GetCurrentProcess(), GetCurrentProcessId(), Kind::App, Vec::new()) };
    let Some(env) = environment.and_then(|env| env.cast::<ICoreWebView2Environment13>().ok()) else {
        done(own.into_iter().collect());
        return;
    };
    // The handler may be dropped without being called; `done` is then
    // never run, and the page simply asks again.
    let done = std::cell::RefCell::new(Some((done, own)));
    let handler = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |result, list| {
        let Some((done, own)) = done.borrow_mut().take() else { return Ok(()) };
        let mut out: Vec<ProcessUse> = own.into_iter().collect();
        if let (Ok(()), Some(list)) = (result, list) {
            out.extend(unsafe { read(&list) });
        }
        done(out);
        Ok(())
    }));
    unsafe {
        let _ = env.GetProcessExtendedInfos(&handler);
    }
}

unsafe fn read(list: &ICoreWebView2ProcessExtendedInfoCollection) -> Vec<ProcessUse> {
    let mut out = Vec::new();
    unsafe {
        let mut count = 0;
        if list.Count(&mut count).is_err() {
            return out;
        }
        for i in 0..count.min(256) {
            let Ok(item) = list.GetValueAtIndex(i) else { continue };
            let Ok(info) = item.ProcessInfo() else { continue };
            let (mut pid, mut kind) = (0i32, COREWEBVIEW2_PROCESS_KIND::default());
            if info.ProcessId(&mut pid).is_err() || info.Kind(&mut kind).is_err() || pid <= 0 {
                continue;
            }
            let frames = item.AssociatedFrameInfos().map(|frames| main_frames(&frames)).unwrap_or_default();
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid as u32);
            let Ok(handle) = handle else { continue };
            out.extend(measure(handle, pid as u32, kind_of(kind), frames));
            let _ = CloseHandle(handle);
        }
    }
    out
}

fn kind_of(kind: COREWEBVIEW2_PROCESS_KIND) -> Kind {
    match kind {
        COREWEBVIEW2_PROCESS_KIND_BROWSER => Kind::Browser,
        COREWEBVIEW2_PROCESS_KIND_RENDERER => Kind::Page,
        COREWEBVIEW2_PROCESS_KIND_GPU => Kind::Gpu,
        COREWEBVIEW2_PROCESS_KIND_UTILITY => Kind::Utility,
        _ => Kind::Other,
    }
}

/// The main-frame ids of the pages that the frames are in.
unsafe fn main_frames(frames: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2FrameInfoCollection) -> Vec<u32> {
    let mut out = Vec::new();
    unsafe {
        let Ok(it) = frames.GetIterator() else { return out };
        for _ in 0..512 {
            let mut has = BOOL(0);
            if it.HasCurrent(&mut has).is_err() || !has.as_bool() {
                break;
            }
            if let Ok(frame) = it.GetCurrent() {
                if let Some(id) = top_of(frame) {
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
            let mut more = BOOL(0);
            if it.MoveNext(&mut more).is_err() || !more.as_bool() {
                break;
            }
        }
    }
    out
}

/// Follow a frame up to its page's main frame; that frame's id.
unsafe fn top_of(frame: ICoreWebView2FrameInfo) -> Option<u32> {
    let mut frame = frame.cast::<ICoreWebView2FrameInfo2>().ok()?;
    unsafe {
        for _ in 0..32 {
            match frame.ParentFrameInfo().ok().and_then(|parent| parent.cast::<ICoreWebView2FrameInfo2>().ok()) {
                Some(parent) => frame = parent,
                None => break,
            }
        }
        let mut id = 0;
        frame.FrameId(&mut id).ok()?;
        Some(id)
    }
}

unsafe fn measure(handle: HANDLE, pid: u32, kind: Kind, frames: Vec<u32>) -> Option<ProcessUse> {
    unsafe {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2 { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        let memory = if K32GetProcessMemoryInfo(handle, &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS, counters.cb).as_bool() {
            counters.PrivateWorkingSetSize as u64
        } else {
            return None;
        };
        let (mut created, mut ended, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let cpu = if GetProcessTimes(handle, &mut created, &mut ended, &mut kernel, &mut user).is_ok() {
            let t = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
            t(kernel) + t(user)
        } else {
            0
        };
        Some(ProcessUse { pid, kind, frames, memory, cpu })
    }
}
