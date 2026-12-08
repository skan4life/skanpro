//! The workers that sites keep behind their pages belong to the profile,
//! not to a tab. Two things about them go through one view each, the
//! oldest there is, and to the next one when that view closes:
//!
//! - What they ask for is shown to one view, to be judged like everything
//!   else (`show`).
//! - Those that hang while starting are stopped: the engine tells of its
//!   workers through the DevTools protocol, and it tells one view about
//!   the workers of every site. `crate::workers` keeps the books.

use super::ViewState;
use crate::trace;
use crate::web::WorkerHook;
use crate::workers::Starts;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2DevToolsProtocolEventReceiver, ICoreWebView2_22, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS,
    COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_SERVICE_WORKER, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_SHARED_WORKER,
};
use webview2_com::{take_pwstr, CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler};
use windows::core::{Interface, HSTRING, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

pub struct Watch {
    /// Told of every worker stopped.
    stopped: WorkerHook,
    /// The views there are, oldest first. (One through which the engine
    /// refused to tell of its workers is not among them any more.)
    views: RefCell<Vec<Weak<ViewState>>>,
    /// The view that is shown what workers ask for.
    shown: RefCell<Weak<ViewState>>,
    /// The view that listens to what the engine tells of its workers.
    through: RefCell<Option<Through>>,
    starts: RefCell<Starts>,
    /// The timer for the next look at `starts`, while a worker is starting.
    timer: Cell<Option<usize>>,
}

struct Through {
    view: Weak<ViewState>,
    core: ICoreWebView2,
    receiver: ICoreWebView2DevToolsProtocolEventReceiver,
    token: i64,
}

thread_local! {
    /// For the timer, which is handed nothing to find its way by. (There
    /// is one engine, hence one watch.)
    static WATCH: RefCell<Weak<Watch>> = const { RefCell::new(Weak::new()) };
}

fn is(one: &Weak<ViewState>, view: &ViewState) -> bool {
    std::ptr::eq(one.as_ptr(), view)
}

impl Watch {
    pub fn new(stopped: WorkerHook) -> Rc<Self> {
        let watch = Rc::new(Self {
            stopped,
            views: RefCell::new(Vec::new()),
            shown: RefCell::new(Weak::new()),
            through: RefCell::new(None),
            starts: RefCell::new(Starts::default()),
            timer: Cell::new(None),
        });
        WATCH.with(|slot| *slot.borrow_mut() = Rc::downgrade(&watch));
        watch
    }

    /// A view has been made, and has its engine.
    pub fn view_made(self: &Rc<Self>, view: &Rc<ViewState>) {
        self.views.borrow_mut().push(Rc::downgrade(view));
        if self.shown.borrow().strong_count() == 0 {
            self.show(view);
        }
        self.ensure();
    }

    /// A view is closing.
    pub fn view_gone(self: &Rc<Self>, view: &ViewState) {
        self.views.borrow_mut().retain(|one| one.strong_count() > 0 && !is(one, view));
        if is(&self.shown.borrow(), view) {
            *self.shown.borrow_mut() = Weak::new();
            // (The oldest that is left. It may be a window that a page
            // opened; there is no better one then.)
            let next = self.views.borrow().iter().find_map(Weak::upgrade);
            if let Some(next) = next {
                self.show(&next);
            }
        }
        let listened = self.through.borrow().as_ref().is_some_and(|through| is(&through.view, view));
        if listened {
            self.release();
            self.ensure();
        }
    }

    /// From now on `view` is shown what the profile's service workers and
    /// shared workers ask for. One view, as the engine's makers advise:
    /// when every view asked to be shown, a window that a page had opened
    /// was shown nothing of what its page's worker asked for, and neither
    /// was any other view (RESEARCH.md 9).
    fn show(&self, view: &Rc<ViewState>) {
        // (Nothing of ours stays borrowed while the engine is called.)
        let Some(core) = view.core.borrow().clone() else { return };
        let workers = COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS(
            COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_SERVICE_WORKER.0 | COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_SHARED_WORKER.0,
        );
        // (An engine too old to tell workers from pages shows what pages
        // ask for only.)
        let asked = core
            .cast::<ICoreWebView2_22>()
            .and_then(|core| unsafe { core.AddWebResourceRequestedFilterWithRequestSourceKinds(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, workers) });
        match asked {
            Ok(()) => {
                *self.shown.borrow_mut() = Rc::downgrade(view);
                if trace::on() {
                    trace::note("workers-shown\ton");
                }
            }
            Err(e) => {
                if trace::on() {
                    trace::note(&format!("workers-shown\tfailed\t{e}"));
                }
            }
        }
    }

    /// See to it that a view listens, if there is one that can.
    fn ensure(self: &Rc<Self>) {
        // (Nothing of ours stays borrowed while the engine is called.)
        while self.through.borrow().is_none() {
            let next = self.views.borrow().iter().find_map(|one| {
                let view = one.upgrade()?;
                let core = view.core.borrow().clone()?;
                Some((view, core))
            });
            let Some((view, core)) = next else { return };
            match unsafe { self.listen(&core) } {
                Ok((receiver, token)) => {
                    *self.through.borrow_mut() = Some(Through { view: Rc::downgrade(&view), core: core.clone(), receiver, token });
                    // The engine reports nothing before it is asked to.
                    if let Err(e) = unsafe { self.ask(&view, &core) } {
                        self.refused(&view, &e.to_string());
                    }
                }
                Err(e) => self.refused(&view, &e.to_string()),
            }
        }
    }

    /// Hear what the engine reports about workers through `core`.
    unsafe fn listen(self: &Rc<Self>, core: &ICoreWebView2) -> windows::core::Result<(ICoreWebView2DevToolsProtocolEventReceiver, i64)> {
        unsafe {
            let receiver = core.GetDevToolsProtocolEventReceiver(&HSTRING::from("ServiceWorker.workerVersionUpdated"))?;
            let watch = Rc::downgrade(self);
            let mut token = 0i64;
            receiver.add_DevToolsProtocolEventReceived(
                &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                    let (Some(watch), Some(args)) = (watch.upgrade(), args) else { return Ok(()) };
                    let mut report = PWSTR::null();
                    args.ParameterObjectAsJson(&mut report)?;
                    watch.reported(&take_pwstr(report));
                    Ok(())
                })),
                &mut token,
            )?;
            Ok((receiver, token))
        }
    }

    /// Ask the engine to report about workers, through `view`.
    unsafe fn ask(self: &Rc<Self>, view: &Rc<ViewState>, core: &ICoreWebView2) -> windows::core::Result<()> {
        let (watch, of) = (Rc::downgrade(self), Rc::downgrade(view));
        let answered = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
            let Some(watch) = watch.upgrade() else { return Ok(()) };
            match result {
                Ok(()) => {
                    if trace::on() {
                        trace::note("workers-watch\ton");
                    }
                }
                Err(e) => {
                    if let Some(view) = of.upgrade() {
                        watch.refused(&view, &format!("{e} {answer}"));
                        watch.ensure();
                    }
                }
            }
            Ok(())
        }));
        unsafe { core.CallDevToolsProtocolMethod(&HSTRING::from("ServiceWorker.enable"), &HSTRING::from("{}"), &answered) }
    }

    /// The engine will not report through `view`: it is not asked again.
    fn refused(&self, view: &ViewState, why: &str) {
        if trace::on() {
            trace::note(&format!("workers-watch\tfailed\t{why}"));
        }
        self.views.borrow_mut().retain(|one| !is(one, view));
        let listened = self.through.borrow().as_ref().is_some_and(|through| is(&through.view, view));
        if listened {
            self.release();
        }
    }

    /// Nobody listens any more. What was known about workers goes with
    /// the listener: the next one is told afresh how things stand.
    fn release(&self) {
        let through = self.through.borrow_mut().take();
        if let Some(through) = through {
            let _ = unsafe { through.receiver.remove_DevToolsProtocolEventReceived(through.token) };
        }
        *self.starts.borrow_mut() = Starts::default();
        self.arm();
    }

    /// The engine reports about workers.
    fn reported(&self, report: &str) {
        if trace::on() {
            trace::note(&format!("workers\t{report}"));
        }
        self.starts.borrow_mut().update(report, Instant::now());
        self.arm();
    }

    /// Set the timer for the next look: for when the first of the workers
    /// now starting will have been at it for too long.
    fn arm(&self) {
        if let Some(timer) = self.timer.take() {
            let _ = unsafe { KillTimer(None, timer) };
        }
        let wait = self.starts.borrow().next_look(Instant::now());
        let Some(wait) = wait else { return };
        // (Rounded up: a look that comes early finds nothing to do.)
        let timer = unsafe { SetTimer(None, 0, wait.as_millis() as u32 + 1, Some(look)) };
        if timer != 0 {
            self.timer.set(Some(timer));
        }
    }

    /// Stop the workers that have been starting for too long.
    fn look(&self) {
        let stuck = self.starts.borrow_mut().stuck(Instant::now());
        let core = self.through.borrow().as_ref().map(|through| through.core.clone());
        if let Some(core) = core {
            for one in stuck {
                if trace::on() {
                    trace::note(&format!("worker-stopped\t{:.0}\t{}\t{}", one.waited.as_secs_f64() * 1000.0, one.version, one.script));
                }
                let version = serde_json::json!({ "versionId": one.version }).to_string();
                let answered = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|result, answer| {
                    if trace::on() {
                        match result {
                            Ok(()) => trace::note("worker-stop\tdone"),
                            Err(e) => trace::note(&format!("worker-stop\tfailed\t{e} {answer}")),
                        }
                    }
                    Ok(())
                }));
                let _ = unsafe { core.CallDevToolsProtocolMethod(&HSTRING::from("ServiceWorker.stopWorker"), &HSTRING::from(version), &answered) };
                (self.stopped)(&one.script, one.waited);
            }
        }
        // (This also ends the timer that brought us here: timers repeat.)
        self.arm();
    }
}

/// The time for a look has come (a timer of this thread, set by `arm`).
unsafe extern "system" fn look(_: HWND, _: u32, timer: usize, _: u32) {
    let watch = WATCH.with(|slot| slot.borrow().upgrade());
    match watch {
        Some(watch) => watch.look(),
        None => {
            let _ = unsafe { KillTimer(None, timer) };
        }
    }
}
