//! Sparkle 2's controller and delegate live on the AppKit thread.
use block2::{Block, RcBlock};
use dispatch2::DispatchQueue;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_app_kit::NSAlert;
use objc2_foundation::{NSBundle, NSFileManager, NSObject, NSObjectProtocol, ns_string};
use std::cell::{Cell, OnceCell, RefCell};

unsafe extern "C" {
    // Reference the exported class directly so the linker retains Sparkle.
    #[link_name = "OBJC_CLASS_$_SPUStandardUpdaterController"]
    static CONTROLLER: AnyClass;
}

struct Updater {
    controller: Retained<AnyObject>,
    // Sparkle holds a weak reference to its delegate.
    _delegate: Retained<UpdateDelegate>,
}

thread_local! {
    static UPDATER: OnceCell<Updater> = const { OnceCell::new() };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static RESUME: RefCell<Option<RcBlock<dyn Fn()>>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct UpdateDelegate;

    unsafe impl NSObjectProtocol for UpdateDelegate {}

    impl UpdateDelegate {
        // SPUUpdaterDelegate passes a non-null block valid for this call.
        #[unsafe(method(updater:shouldPostponeRelaunchForUpdate:untilInvokingBlock:))]
        fn postpone(&self, _updater: &AnyObject, _item: &AnyObject, install: &Block<dyn Fn()>) -> bool {
            postpone_if_busy(install)
        }
    }
);

fn postpone_if_busy(install: &Block<dyn Fn()>) -> bool {
    let busy = BUSY.get();
    if busy {
        RESUME.replace(Some(install.copy()));
    }
    busy
}

fn resume_if_idle() {
    if !BUSY.get()
        && let Some(install) = RESUME.take()
    {
        install.call(());
    }
}

pub(super) fn start() -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let bundle = NSBundle::mainBundle();
    if bundle
        .objectForInfoDictionaryKey(ns_string!("SUPublicEDKey"))
        .is_none()
    {
        return false;
    }
    let path = bundle.bundlePath();
    if !NSFileManager::defaultManager().isWritableFileAtPath(&path)
        && (path.to_string().starts_with("/Volumes/")
            || path.to_string().contains("/AppTranslocation/"))
    {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(ns_string!(
            "Move Open360 Link to Applications to enable updates."
        ));
        alert.runModal();
        return false;
    }
    // SAFETY: Signatures match SPUStandardUpdaterController.h. Both objects
    // are retained on the main thread for the lifetime of the app.
    UPDATER.with(|slot| {
        slot.get_or_init(|| unsafe {
            let delegate: Retained<UpdateDelegate> = msg_send![UpdateDelegate::alloc(mtm), init];
            let controller: Allocated<AnyObject> = msg_send![&CONTROLLER, alloc];
            let controller = msg_send![controller, initWithStartingUpdater: Bool::YES,
                updaterDelegate: &*delegate, userDriverDelegate: None::<&AnyObject>];
            Updater {
                controller,
                _delegate: delegate,
            }
        });
    });
    true
}

pub(super) fn recording(active: bool) -> bool {
    BUSY.set(active);
    if !active && RESUME.with_borrow(Option::is_some) {
        // Finish unwinding camera callbacks before requesting termination.
        DispatchQueue::main().exec_async(resume_if_idle);
    }
    true
}

fn with_controller<T>(f: impl FnOnce(&AnyObject) -> T) -> T {
    UPDATER.with(|slot| {
        f(&slot
            .get()
            .expect("updater started on main thread")
            .controller)
    })
}

pub(super) fn check() {
    with_controller(|controller| unsafe {
        msg_send![controller, checkForUpdates: None::<&AnyObject>]
    })
}

pub(super) fn automatic() -> bool {
    with_controller(|controller| unsafe {
        let updater: Retained<AnyObject> = msg_send![controller, updater];
        let enabled: Bool = msg_send![&*updater, automaticallyChecksForUpdates];
        enabled.as_bool()
    })
}

pub(super) fn set_automatic(enabled: bool) {
    with_controller(|controller| unsafe {
        let updater: Retained<AnyObject> = msg_send![controller, updater];
        msg_send![&*updater, setAutomaticallyChecksForUpdates: Bool::new(enabled)]
    })
}

#[test]
fn deferred_install_resumes_once_after_recording() {
    use std::rc::Rc;
    let calls = Rc::new(Cell::new(0));
    let observed = calls.clone();
    let install = RcBlock::new(move || observed.set(observed.get() + 1));
    assert!(!postpone_if_busy(&install));
    recording(true);
    assert!(postpone_if_busy(&install));
    drop(install);
    resume_if_idle();
    assert_eq!(calls.get(), 0);
    BUSY.set(false);
    resume_if_idle();
    resume_if_idle();
    assert_eq!(calls.get(), 1);
}
