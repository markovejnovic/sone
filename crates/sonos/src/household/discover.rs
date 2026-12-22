//! Bonjour discovery of `_sonos._tcp`, run until a topology arrives.
//!
//! Each resolved instance carries TXT `uuid` and `location` (the UPnP description on `:1400`);
//! the SRV port is the TLS API and is ignored. One live player is enough: its topology lists the
//! rest, so the actor drops the [`Discovery`] as soon as one answers.
//!
//! The system's `mDNSResponder` does the multicast (`dns_sd.h`), so an iPhone asks only for
//! `NSBonjourServices`; an app that opens its own mDNS socket needs Apple's multicast entitlement
//! there. The browse and every resolve share one connection whose replies run on a private serial
//! queue. `dns_sd` does no locking, so once the connection is on that queue nothing touches it
//! anywhere else, and a search spawns no thread of its own.

#![allow(unsafe_code, reason = "dns_sd.h, which nothing in the tree binds")]

#[cfg(not(target_vendor = "apple"))]
compile_error!("dial-sonos finds players through Apple's dns_sd; another platform needs its own");

use std::ffi::{CStr, c_char, c_void};
use std::net::SocketAddrV4;
use std::ptr::{self, NonNull};

use dispatch2::{DispatchQueue, DispatchRetained};
use log::{debug, warn};

use super::Msg;
use crate::model::PlayerId;
use crate::wire::topology::location_addr;

const SERVICE: &CStr = c"_sonos._tcp";
const DOMAIN: &CStr = c"local.";

#[derive(Debug, thiserror::Error)]
pub enum DiscoveryError {
    #[error("Bonjour {call} failed: dns_sd error {code}")]
    DnsSd { call: &'static str, code: i32 },
}

/// What the replies reach through their context pointer.
struct Search {
    msgs: flume::Sender<Msg>,
    /// The shared connection every resolve joins; never changes once the search starts.
    conn: ffi::ServiceRef,
}

pub struct Discovery {
    queue: DispatchRetained<DispatchQueue>,
    conn: Connection,
    /// Boxed, so its address (the replies' context) stays put; freed after the connection closes.
    search: NonNull<Search>,
}

// SAFETY: the connection and the search are used only by replies on the queue, and dropped only
// after the connection is closed on that queue, whichever thread owns the Discovery.
unsafe impl Send for Discovery {}

impl std::fmt::Debug for Discovery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Discovery").finish_non_exhaustive()
    }
}

impl Discovery {
    /// Browse `_sonos._tcp` and forward every resolved player to the actor as [`Msg::Found`].
    pub fn start(msgs: flume::Sender<Msg>) -> Result<Self, DiscoveryError> {
        let mut conn = ptr::null_mut();
        // SAFETY: dns_sd writes a new connection into `conn`.
        check("DNSServiceCreateConnection", unsafe {
            ffi::DNSServiceCreateConnection(&raw mut conn)
        })?;
        let conn = Connection(conn);
        let search = NonNull::from(Box::leak(Box::new(Search { msgs, conn: conn.0 })));
        let queue = DispatchQueue::new("sonos-bonjour", None);
        // Nothing reads the connection before it is on the queue, so the browse is added here.
        let mut browse = conn.0;
        // SAFETY: a shared operation on the connection just made, with C strings that outlive the
        // call and a context that outlives the connection.
        let browsing = check("DNSServiceBrowse", unsafe {
            ffi::DNSServiceBrowse(
                &raw mut browse,
                ffi::FLAG_SHARE_CONNECTION,
                ffi::ANY_INTERFACE,
                SERVICE.as_ptr(),
                DOMAIN.as_ptr(),
                found,
                search.as_ptr().cast(),
            )
        });
        let scheduled = browsing.and_then(|()| {
            let raw_queue = DispatchRetained::as_ptr(&queue).as_ptr().cast::<c_void>();
            // SAFETY: a serial queue, which `queue` keeps alive as long as the connection.
            check("DNSServiceSetDispatchQueue", unsafe {
                ffi::DNSServiceSetDispatchQueue(conn.0, raw_queue)
            })
        });
        if let Err(err) = scheduled {
            // SAFETY: not on a queue, so this thread may close it; no reply ever ran.
            unsafe {
                ffi::DNSServiceRefDeallocate(conn.0);
                drop(Box::from_raw(search.as_ptr()));
            }
            return Err(err);
        }
        Ok(Self {
            queue,
            conn,
            search,
        })
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        let conn = Connection(self.conn.0);
        // SAFETY: closed on the queue it was scheduled on, as dns_sd requires; that ends the
        // browse and every resolve, and with them the replies.
        self.queue.exec_sync(move || unsafe { conn.close() });
        // SAFETY: no reply runs once the connection is closed, so nothing else holds the search.
        drop(unsafe { Box::from_raw(self.search.as_ptr()) });
    }
}

/// The shared connection, moved onto its queue to be closed there.
struct Connection(ffi::ServiceRef);

// SAFETY: moved only to reach the queue the connection runs on.
unsafe impl Send for Connection {}

impl Connection {
    /// Closes the connection and every operation sharing it.
    ///
    /// # Safety
    /// Only on the connection's queue, and only once.
    unsafe fn close(self) {
        // SAFETY: the caller's.
        unsafe { ffi::DNSServiceRefDeallocate(self.0) };
    }
}

const fn check(call: &'static str, code: ffi::Error) -> Result<(), DiscoveryError> {
    if code == ffi::NO_ERROR {
        Ok(())
    } else {
        Err(DiscoveryError::DnsSd { call, code })
    }
}

/// The browse's reply: a `_sonos._tcp` instance came or went.
#[allow(clippy::too_many_arguments, reason = "dns_sd's reply signature")]
extern "C" fn found(
    _browse: ffi::ServiceRef,
    flags: ffi::Flags,
    interface: u32,
    error: ffi::Error,
    name: *const c_char,
    regtype: *const c_char,
    domain: *const c_char,
    context: *mut c_void,
) {
    if error != ffi::NO_ERROR {
        warn!("Bonjour browse failed: dns_sd error {error}");
        return;
    }
    if flags & ffi::FLAG_ADD == 0 {
        return;
    }
    // SAFETY: the context is the Search, which outlives the connection these replies come from.
    let search = unsafe { &*context.cast::<Search>() };
    let mut resolve = search.conn;
    // SAFETY: on the queue; the strings are the reply's own, valid for this call, and dns_sd
    // copies them.
    let code = unsafe {
        ffi::DNSServiceResolve(
            &raw mut resolve,
            ffi::FLAG_SHARE_CONNECTION,
            interface,
            name,
            regtype,
            domain,
            resolved,
            context,
        )
    };
    if let Err(err) = check("DNSServiceResolve", code) {
        warn!("{err}");
    }
}

/// A resolve's reply: an instance's TXT record, read once.
#[allow(clippy::too_many_arguments, reason = "dns_sd's reply signature")]
extern "C" fn resolved(
    resolve: ffi::ServiceRef,
    _flags: ffi::Flags,
    _interface: u32,
    error: ffi::Error,
    fullname: *const c_char,
    _host: *const c_char,
    _port: u16,
    txt_len: u16,
    txt: *const u8,
    context: *mut c_void,
) {
    if error == ffi::NO_ERROR {
        // SAFETY: the reply's own name and TXT record, valid until it returns; the context is
        // the Search, which outlives the connection.
        let (name, txt, search) = unsafe {
            (
                CStr::from_ptr(fullname).to_string_lossy(),
                if txt.is_null() {
                    &[][..]
                } else {
                    std::slice::from_raw_parts(txt, txt_len.into())
                },
                &*context.cast::<Search>(),
            )
        };
        forward(&name, txt, &search.msgs);
    } else {
        warn!("Bonjour resolve failed: dns_sd error {error}");
    }
    // One answer is enough; a resolve left open keeps asking the network.
    // SAFETY: on the queue, after the last use of the reply's arguments; dns_sd lets a reply end
    // its own operation, and the closed connection skips it later.
    unsafe { ffi::DNSServiceRefDeallocate(resolve) };
}

fn forward(name: &str, txt: &[u8], msgs: &flume::Sender<Msg>) {
    let Some((player, addr)) = player_of(name, txt) else {
        return;
    };
    debug!("Bonjour found {player} at {addr}");
    // A closed channel means the household has stopped and is about to drop this search.
    let _ = msgs.send(Msg::Found { player, addr });
}

fn player_of(name: &str, txt: &[u8]) -> Option<(PlayerId, SocketAddrV4)> {
    let uuid = txt_value(txt, "uuid")?;
    let location = txt_value(txt, "location")?;
    let Ok(player) = PlayerId::new(uuid) else {
        warn!("skipping Bonjour instance {name}: uuid {uuid:?}");
        return None;
    };
    let Some(addr) = location_addr(location) else {
        warn!("skipping {player}: location {location:?}");
        return None;
    };
    Some((player, addr))
}

/// The UTF-8 value of `key` in a DNS TXT record (RFC 6763 section 6), if it has one.
fn txt_value<'a>(txt: &'a [u8], key: &str) -> Option<&'a str> {
    let mut rest = txt;
    while let Some((&len, tail)) = rest.split_first() {
        let (entry, after) = tail.split_at_checked(len.into())?;
        rest = after;
        let mut pair = entry.splitn(2, |&byte| byte == b'=');
        let (Some(name), Some(value)) = (pair.next(), pair.next()) else {
            continue;
        };
        if name.eq_ignore_ascii_case(key.as_bytes()) {
            return std::str::from_utf8(value).ok();
        }
    }
    None
}

/// The slice of `dns_sd.h` this module calls.
mod ffi {
    use std::ffi::{c_char, c_void};

    /// `DNSServiceRef`, an opaque `struct _DNSServiceRef_t *`.
    pub type ServiceRef = *mut c_void;
    pub type Flags = u32;
    pub type Error = i32;

    pub const NO_ERROR: Error = 0;
    pub const FLAG_ADD: Flags = 0x2;
    pub const FLAG_SHARE_CONNECTION: Flags = 0x4000;
    pub const ANY_INTERFACE: u32 = 0;

    pub type BrowseReply = extern "C" fn(
        ServiceRef,
        Flags,
        u32,
        Error,
        *const c_char,
        *const c_char,
        *const c_char,
        *mut c_void,
    );
    /// The port is in network byte order.
    pub type ResolveReply = extern "C" fn(
        ServiceRef,
        Flags,
        u32,
        Error,
        *const c_char,
        *const c_char,
        u16,
        u16,
        *const u8,
        *mut c_void,
    );

    // libSystem, linked into every Apple binary.
    unsafe extern "C" {
        pub fn DNSServiceCreateConnection(conn: *mut ServiceRef) -> Error;
        pub fn DNSServiceSetDispatchQueue(conn: ServiceRef, queue: *mut c_void) -> Error;
        pub fn DNSServiceBrowse(
            op: *mut ServiceRef,
            flags: Flags,
            interface: u32,
            regtype: *const c_char,
            domain: *const c_char,
            reply: BrowseReply,
            context: *mut c_void,
        ) -> Error;
        pub fn DNSServiceResolve(
            op: *mut ServiceRef,
            flags: Flags,
            interface: u32,
            name: *const c_char,
            regtype: *const c_char,
            domain: *const c_char,
            reply: ResolveReply,
            context: *mut c_void,
        ) -> Error;
        pub fn DNSServiceRefDeallocate(op: ServiceRef);
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn record(entries: &[&str]) -> Vec<u8> {
        entries
            .iter()
            .flat_map(|entry| {
                let len = u8::try_from(entry.len()).expect("a test entry fits a TXT string");
                std::iter::once(len).chain(entry.bytes())
            })
            .collect()
    }

    #[rstest]
    #[case::later_entry(record(&["vers=3", "uuid=RINCON_1"]), "uuid", Some("RINCON_1"))]
    #[case::any_case(record(&["UUID=RINCON_1"]), "uuid", Some("RINCON_1"))]
    #[case::equals_in_value(record(&["location=http://h/?a=b"]), "location", Some("http://h/?a=b"))]
    #[case::empty_value(record(&["uuid="]), "uuid", Some(""))]
    #[case::no_value(record(&["uuid", "uuid=RINCON_2"]), "uuid", Some("RINCON_2"))]
    #[case::longer_name(record(&["uuidx=RINCON_1"]), "uuid", None)]
    #[case::absent(record(&["vers=3"]), "uuid", None)]
    #[case::empty(Vec::new(), "uuid", None)]
    #[case::truncated(vec![9, b'u', b'u', b'i', b'd'], "uuid", None)]
    #[case::not_utf8(vec![6, b'u', b'u', b'i', b'd', b'=', 0xff], "uuid", None)]
    fn txt_value_reads_one_key(
        #[case] txt: Vec<u8>,
        #[case] key: &str,
        #[case] expected: Option<&str>,
    ) {
        assert_eq!(txt_value(&txt, key), expected);
    }
}
