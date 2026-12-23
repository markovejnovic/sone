#![allow(unsafe_code)]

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

struct Search {
    msgs: flume::Sender<Msg>,
    conn: ffi::ServiceRef,
}

pub struct Discovery {
    queue: DispatchRetained<DispatchQueue>,
    conn: Connection,
    search: NonNull<Search>,
}

unsafe impl Send for Discovery {}

impl std::fmt::Debug for Discovery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Discovery").finish_non_exhaustive()
    }
}

impl Discovery {
    pub fn start(msgs: flume::Sender<Msg>) -> Result<Self, DiscoveryError> {
        let mut conn = ptr::null_mut();
        check("DNSServiceCreateConnection", unsafe {
            ffi::DNSServiceCreateConnection(&raw mut conn)
        })?;
        let conn = Connection(conn);
        let search = NonNull::from(Box::leak(Box::new(Search { msgs, conn: conn.0 })));
        let queue = DispatchQueue::new("sonos-bonjour", None);
        let mut browse = conn.0;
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
            check("DNSServiceSetDispatchQueue", unsafe {
                ffi::DNSServiceSetDispatchQueue(conn.0, raw_queue)
            })
        });
        if let Err(err) = scheduled {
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
        self.queue.exec_sync(move || unsafe { conn.close() });
        drop(unsafe { Box::from_raw(self.search.as_ptr()) });
    }
}

struct Connection(ffi::ServiceRef);

unsafe impl Send for Connection {}

impl Connection {
    unsafe fn close(self) {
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

#[allow(clippy::too_many_arguments)]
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
    let search = unsafe { &*context.cast::<Search>() };
    let mut resolve = search.conn;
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

#[allow(clippy::too_many_arguments)]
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
    unsafe { ffi::DNSServiceRefDeallocate(resolve) };
}

fn forward(name: &str, txt: &[u8], msgs: &flume::Sender<Msg>) {
    let Some((player, addr)) = player_of(name, txt) else {
        return;
    };
    debug!("Bonjour found {player} at {addr}");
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

mod ffi {
    use std::ffi::{c_char, c_void};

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
