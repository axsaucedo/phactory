// phactory-notify: the little app that shows ph's notifications. macOS lets only an
// app bundle with an identifier of its own post them, and names the notifications
// and their entry in System Settings after it, so ph cannot do it itself.
//
// It decides nothing: the daemon says what to show (src/notify.rs in ph). It
// runs once per notification and leaves. When a notification is clicked macOS starts it
// again, with no arguments, and it asks the daemon to focus the pane and
// brings Ghostty forward. So nothing has to stay running, and a click works
// after the daemon was restarted.
//
//   phactory-notify post ID PANE SOCK SOUND TITLE BODY   show a notification, in place of the last with this ID
//   phactory-notify clear ID...          take those notifications away; `all` for every one
//   phactory-notify ask                  have macOS ask the owner for permission, and wait for the answer
//   phactory-notify status               the permission, without asking
//   phactory-notify list                 the notifications in Notification Centre now
//   phactory-notify click TARGET         what a click on a notification does; TARGET is PANE@SOCK
//   phactory-notify                      started by macOS for a click
//
// Two more things for `post` come in the environment, so that a ph and an app
// of different versions still understand each other: PH_BANNER_SUBTITLE, and
// PH_BANNER_BUTTON, the words of a button that does what a click does.
//
// With PH_NOTIFY_DRY=FILE it writes a line to FILE instead of asking macOS
// for anything: the tests run on the owner's machine while he works.
use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, class, define_class, msg_send};
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSError, NSSet, NSString};
use objc2_user_notifications::*;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::ptr::NonNull;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

// Only for NSApplication: without its event loop macOS does not hand over a
// click that started us.
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

/// The key under which a notification carries PANE@SOCK for its click.
const TARGET: &str = "target";
/// The kind of notification that has a button. macOS wants the kinds named first.
const KIND: &str = "button";
const GHOSTTY: &str = "com.mitchellh.ghostty";
/// Longest any one call to macOS may take.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long the owner has to answer the question for permission.
const ANSWER: Duration = Duration::from_secs(120);

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let done = match a[..] {
        ["click", target] => {
            click(target);
            Ok(())
        }
        _ if dry(&a.join("\t")) => Ok(()),
        // Without a bundle the notification centre throws, which would only
        // say "abort".
        _ if NSBundle::mainBundle().bundleIdentifier().is_none() => Err("this runs only inside its app bundle (make helper)".into()),
        ["post", id, pane, sock, sound, title, body] => post(id, &format!("{pane}@{sock}"), sound == "sound", title, body),
        ["clear", ref ids @ ..] => clear(ids),
        ["ask"] => ask(),
        ["status"] => status().map(|s| println!("{}", s.1)),
        ["list"] => list(),
        [] => wait_for_click(),
        _ => Err("see the top of helper/src/main.rs for what to say".into()),
    };
    if let Err(e) = done {
        eprintln!("phactory-notify: {e}");
        std::process::exit(1);
    }
}

/// In a test: note what would have been done. False when this is no test.
fn dry(line: &str) -> bool {
    let Some(file) = std::env::var_os("PH_NOTIFY_DRY") else { return false };
    let f = std::fs::OpenOptions::new().create(true).append(true).open(file);
    let more: String = [extra("SUBTITLE"), extra("BUTTON")].iter().filter(|w| !w.is_empty()).map(|w| format!("\t{w}")).collect();
    // One write for the line, so two of us at once do not mix theirs.
    let _ = f.and_then(|mut f| f.write_all(format!("{line}{more}\n").as_bytes()));
    true
}

/// What the environment says of a notification, empty if nothing.
fn extra(what: &str) -> String {
    std::env::var(format!("PH_BANNER_{what}")).unwrap_or_default()
}

fn centre() -> Retained<UNUserNotificationCenter> {
    UNUserNotificationCenter::currentNotificationCenter()
}

/// The permission: whether we may post, and in words.
fn status() -> Result<(bool, String), String> {
    let (tx, rx) = channel();
    let got = RcBlock::new(move |s: NonNull<UNNotificationSettings>| {
        // SAFETY: macOS passes settings that live as long as this call.
        let s = unsafe { s.as_ref() };
        let auth = s.authorizationStatus();
        let ok = matches!(auth, UNAuthorizationStatus::Authorized | UNAuthorizationStatus::Provisional);
        let word = match auth {
            UNAuthorizationStatus::NotDetermined => "not asked yet",
            UNAuthorizationStatus::Denied => "denied",
            UNAuthorizationStatus::Provisional => "allowed, but only in Notification Centre",
            _ if s.alertSetting() == UNNotificationSetting::Enabled => "allowed",
            _ => "allowed, but notifications are off",
        };
        let _ = tx.send((ok, word.to_string()));
    });
    centre().getNotificationSettingsWithCompletionHandler(&got);
    rx.recv_timeout(PATIENCE).map_err(|_| "macOS did not say whether we may post".into())
}

/// Ask, and wait for the owner. The first answer macOS gives can be a "no"
/// while its question is still on the screen, so the settings decide.
fn ask() -> Result<(), String> {
    let quiet = std::env::var_os("PH_NOTIFY_QUIET").is_some(); // no question, no notifications: for trying things out
    let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound | if quiet { UNAuthorizationOptions::Provisional } else { UNAuthorizationOptions(0) };
    let (tx, rx) = channel();
    let answered = RcBlock::new(move |_: Bool, e: *mut NSError| {
        // SAFETY: null, or an error that lives as long as this call.
        let _ = tx.send(unsafe { e.as_ref() }.map(|e| e.localizedDescription().to_string()));
    });
    centre().requestAuthorizationWithOptions_completionHandler(options, &answered);
    let until = Instant::now() + ANSWER;
    let (mut said, mut error) = (None, None);
    loop {
        if let Ok(e) = rx.try_recv() {
            (said, error) = (Some(Instant::now()), e);
        }
        let (ok, word) = status()?;
        // A "no" is believed once it has stood for a while.
        let settled = said.is_some_and(|t| t.elapsed() > Duration::from_secs(20)) || (word == "denied" && said.is_some_and(|t| t.elapsed() > Duration::from_secs(2)));
        if ok || settled || Instant::now() > until {
            println!("{word}");
            return match error {
                Some(e) if !ok => Err(e),
                _ => Ok(()),
            };
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn post(id: &str, target: &str, sound: bool, title: &str, body: &str) -> Result<(), String> {
    let (ok, word) = status()?;
    if !ok {
        return Err(format!("macOS does not let us post: {word}"));
    }
    let c = UNMutableNotificationContent::new();
    c.setTitle(&NSString::from_str(title));
    c.setSubtitle(&NSString::from_str(&extra("SUBTITLE")));
    c.setBody(&NSString::from_str(body));
    let button = extra("BUTTON");
    if !button.is_empty() {
        // In front, as a click is: then macOS lets us bring Ghostty forward.
        let go = UNNotificationAction::actionWithIdentifier_title_options(&NSString::from_str("go"), &NSString::from_str(&button), UNNotificationActionOptions::Foreground);
        let kind = UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(&NSString::from_str(KIND), &NSArray::from_retained_slice(&[go]), &NSArray::new(), UNNotificationCategoryOptions::empty());
        centre().setNotificationCategories(&NSSet::from_retained_slice(&[kind]));
        c.setCategoryIdentifier(&NSString::from_str(KIND));
    }
    let info = NSDictionary::from_slices(&[&*NSString::from_str(TARGET)], &[&*NSString::from_str(target)]);
    // SAFETY: a dictionary of strings, which is one of the kinds allowed.
    unsafe { c.setUserInfo(info.cast_unchecked()) };
    if sound {
        c.setSound(Some(&UNNotificationSound::defaultSound()));
    }
    let r = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(id), &c, None);
    let (tx, rx) = channel();
    let added = RcBlock::new(move |e: *mut NSError| {
        // SAFETY: null, or an error that lives as long as this call.
        let _ = tx.send(unsafe { e.as_ref() }.map(|e| e.localizedDescription().to_string()));
    });
    centre().addNotificationRequest_withCompletionHandler(&r, Some(&added));
    match rx.recv_timeout(PATIENCE) {
        Ok(None) => Ok(()),
        Ok(Some(e)) => Err(e),
        Err(_) => Err("macOS did not answer".into()),
    }
}

fn clear(ids: &[&str]) -> Result<(), String> {
    if ids == ["all"] {
        centre().removeAllDeliveredNotifications();
    } else {
        let ids: Vec<_> = ids.iter().map(|i| NSString::from_str(i)).collect();
        centre().removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(&ids));
    }
    // Taking away has no answer of its own. Asking what is left does, and
    // comes after it, so we do not leave before it is done.
    delivered().map(|_| ())
}

/// What a notification carries for its click, empty if it has none.
fn target(c: &UNNotificationContent) -> String {
    let t = c.userInfo().objectForKey(&NSString::from_str(TARGET));
    t.and_then(|t| t.downcast::<NSString>().ok()).map(|t| t.to_string()).unwrap_or_default()
}

fn delivered() -> Result<Vec<String>, String> {
    let (tx, rx) = channel();
    let got = RcBlock::new(move |l: NonNull<NSArray<UNNotification>>| {
        // SAFETY: macOS passes a list that lives as long as this call.
        let l = unsafe { l.as_ref() };
        let line = |n: Retained<UNNotification>| {
            let (r, c) = (n.request(), n.request().content());
            format!("{}\t{}\t{}\t{}", r.identifier(), c.title(), c.body(), target(&c))
        };
        let _ = tx.send(l.iter().map(line).collect());
    });
    centre().getDeliveredNotificationsWithCompletionHandler(&got);
    rx.recv_timeout(PATIENCE).map_err(|_| "macOS did not answer".into())
}

fn list() -> Result<(), String> {
    delivered()?.iter().for_each(|l| println!("{l}"));
    Ok(())
}

/// Focus the pane, then bring Ghostty forward: in this order the window comes
/// up with the pane already in it. `open` is what a click in the Dock does; it
/// needs no permission to control another app, as Apple events would.
fn click(target: &str) {
    if let Some((pane, sock)) = target.split_once('@')
        && let Err(e) = focus(pane, sock)
    {
        // The daemon may be gone, or the pane: Ghostty still comes forward.
        eprintln!("phactory-notify: cannot focus {pane}: {e}");
    }
    if !dry(&format!("open\t{GHOSTTY}")) {
        let _ = std::process::Command::new("/usr/bin/open").args(["-b", GHOSTTY]).status();
    }
}

/// One request to the daemon (docs/protocol.md section 2). It says no
/// protocol version, so a notification from before an upgrade still works.
fn focus(pane: &str, sock: &str) -> std::io::Result<()> {
    let name: String = pane.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '\\')).collect();
    let req = format!(r#"{{"op":"focus","pane":"{name}"}}"#);
    let mut s = UnixStream::connect(sock)?;
    s.set_read_timeout(Some(PATIENCE))?;
    s.write_all(b"J")?;
    s.write_all(&(req.len() as u32).to_be_bytes())?;
    s.write_all(req.as_bytes())?;
    let mut reply = Vec::new();
    s.read_to_end(&mut reply)?;
    let reply = String::from_utf8_lossy(&reply[5.min(reply.len())..]).into_owned();
    if reply.contains(r#""ok":true"#) { Ok(()) } else { Err(std::io::Error::other(reply)) }
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    struct Clicks;

    unsafe impl NSObjectProtocol for Clicks {}

    unsafe impl UNUserNotificationCenterDelegate for Clicks {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn clicked(&self, _: &UNUserNotificationCenter, r: &UNNotificationResponse, done: &DynBlock<dyn Fn()>) {
            click(&target(&r.notification().request().content()));
            done.call(());
            leave_in(Duration::from_millis(500));
        }
    }
);

fn leave_in(t: Duration) {
    std::thread::spawn(move || {
        std::thread::sleep(t);
        std::process::exit(0);
    });
}

fn wait_for_click() -> Result<(), String> {
    // SAFETY: `init` of NSObject on a class of ours without fields.
    let clicks: Retained<Clicks> = unsafe { msg_send![Clicks::alloc(), init] };
    // Before the event loop starts, or the click that started us is lost.
    centre().setDelegate(Some(ProtocolObject::from_ref(&*clicks)));
    leave_in(Duration::from_secs(10));
    // SAFETY: on the main thread, as AppKit demands; `run` takes nothing.
    unsafe {
        let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![&*app, run];
    }
    Ok(())
}
