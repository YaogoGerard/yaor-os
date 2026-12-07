//! Interface D-Bus standard `org.freedesktop.Notifications` (ADR-032).
//!
//! YAOR garde son démon `yaor-notifyd` — c'est lui qui rend les cartes et
//! tient l'historique lu par le panel et le centre — mais il parle désormais
//! la spécification publique, via **sd-bus** (libsystemd, déjà présent dans
//! l'image pour systemd et mako). Aucune dépendance cargo nouvelle : le
//! protocole privé YN1 reste servi comme alias de compatibilité (décision 3
//! de l'ADR-032), et `yaor-notify` s'en sert en repli.
//!
//! Ce module ne fait aucune politique d'affichage : il décode un appel,
//! alloue un identifiant, le remet au démon par [`Server::drain`], et émet
//! les signaux `NotificationClosed` / `ActionInvoked` que la boucle lui
//! demande. Toute la logique testable (urgence, délais, file) reste dans
//! `lib.rs` ; ici, uniquement la glue sd-bus.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use crate::{Notification, Urgency};

/// Nom bien connu du service de notifications Freedesktop.
pub const BUS_NAME: &str = "org.freedesktop.Notifications";
/// Objet unique du service.
pub const OBJECT_PATH: &str = "/org/freedesktop/Notifications";

/// Raisons de `NotificationClosed` (spec 1.2).
pub const REASON_EXPIRED: u32 = 1;
pub const REASON_DISMISSED: u32 = 2;
pub const REASON_CLOSED: u32 = 3;

// ------------------------------------------------------------------ FFI sd-bus
//
// Sous-ensemble strictement nécessaire. Les types sont opaques : seul le
// pointeur compte, et toutes les fonctions rendent un entier négatif (errno)
// en cas d'échec. Les variadiques sont appelées, jamais définies (stable).

#[repr(C)]
struct SdBus {
    _p: [u8; 0],
}
#[repr(C)]
struct SdBusMessage {
    _p: [u8; 0],
}
#[repr(C)]
struct SdBusSlot {
    _p: [u8; 0],
}
#[repr(C)]
#[allow(dead_code)] // lue et écrite par sd-bus à travers le pointeur
struct SdBusError {
    name: *const c_char,
    message: *const c_char,
    need_free: c_int,
}

type MessageHandler = unsafe extern "C" fn(*mut SdBusMessage, *mut c_void, *mut SdBusError) -> c_int;

#[link(name = "systemd")]
extern "C" {
    fn sd_bus_open_user(ret: *mut *mut SdBus) -> c_int;
    fn sd_bus_unref(bus: *mut SdBus);
    fn sd_bus_flush(bus: *mut SdBus) -> c_int;
    fn sd_bus_get_fd(bus: *mut SdBus) -> c_int;
    fn sd_bus_process(bus: *mut SdBus, ret: *mut *mut SdBusMessage) -> c_int;
    fn sd_bus_request_name(bus: *mut SdBus, name: *const c_char, flags: u64) -> c_int;
    fn sd_bus_add_object(
        bus: *mut SdBus,
        slot: *mut *mut SdBusSlot,
        path: *const c_char,
        callback: MessageHandler,
        userdata: *mut c_void,
    ) -> c_int;
    fn sd_bus_send(bus: *mut SdBus, m: *mut SdBusMessage, cookie: *mut u64) -> c_int;
    fn sd_bus_call(
        bus: *mut SdBus,
        m: *mut SdBusMessage,
        usec: u64,
        error: *mut SdBusError,
        ret: *mut *mut SdBusMessage,
    ) -> c_int;
    fn sd_bus_message_unref(m: *mut SdBusMessage);
    fn sd_bus_message_new_method_call(
        bus: *mut SdBus,
        ret: *mut *mut SdBusMessage,
        destination: *const c_char,
        path: *const c_char,
        interface: *const c_char,
        member: *const c_char,
    ) -> c_int;
    fn sd_bus_message_new_method_return(
        call: *mut SdBusMessage,
        ret: *mut *mut SdBusMessage,
    ) -> c_int;
    fn sd_bus_message_new_signal(
        bus: *mut SdBus,
        ret: *mut *mut SdBusMessage,
        path: *const c_char,
        interface: *const c_char,
        member: *const c_char,
    ) -> c_int;
    fn sd_bus_reply_method_return(m: *mut SdBusMessage, types: *const c_char, ...) -> c_int;
    fn sd_bus_reply_method_errorf(
        m: *mut SdBusMessage,
        name: *const c_char,
        format: *const c_char,
        ...
    ) -> c_int;
    fn sd_bus_message_append(m: *mut SdBusMessage, types: *const c_char, ...) -> c_int;
    fn sd_bus_message_open_container(
        m: *mut SdBusMessage,
        t: c_char,
        contents: *const c_char,
    ) -> c_int;
    fn sd_bus_message_close_container(m: *mut SdBusMessage) -> c_int;
    fn sd_bus_message_enter_container(
        m: *mut SdBusMessage,
        t: c_char,
        contents: *const c_char,
    ) -> c_int;
    fn sd_bus_message_exit_container(m: *mut SdBusMessage) -> c_int;
    fn sd_bus_message_at_end(m: *mut SdBusMessage, complete: c_int) -> c_int;
    fn sd_bus_message_peek_type(
        m: *mut SdBusMessage,
        t: *mut c_char,
        sig: *mut *const c_char,
    ) -> c_int;
    fn sd_bus_message_read(m: *mut SdBusMessage, types: *const c_char, ...) -> c_int;
    fn sd_bus_message_skip(m: *mut SdBusMessage, types: *const c_char) -> c_int;
    fn sd_bus_message_get_interface(m: *mut SdBusMessage) -> *const c_char;
    fn sd_bus_message_get_member(m: *mut SdBusMessage) -> *const c_char;
    fn sd_bus_error_free(error: *mut SdBusError);
}

// Constantes du protocole (sd-bus-protocol.h). Pour les conteneurs, sd-bus
// attend le code « begin » : entrée de dictionnaire 'e', variante 'v'.
const TYPE_ARRAY: u8 = b'a';
const TYPE_VARIANT: u8 = b'v';
const TYPE_DICT_ENTRY: u8 = b'e';
const TYPE_STRING: u8 = b's';
const TYPE_BYTE: u8 = b'y';

fn cs(s: &str) -> CString {
    // Les chaînes D-Bus ne peuvent pas contenir NUL ; le retirer est plus
    // sûr que paniquer sur une entrée d'application mal formée.
    CString::new(s.replace('\0', "")).unwrap_or_else(|_| CString::new("").unwrap())
}

fn as_cstr(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY : sd-bus garantit une chaîne UTF-8 terminée par NUL pendant
    // la durée de l'appel ; on la copie immédiatement.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// Ce que le démon doit traiter après un tour de bus.
#[derive(Debug)]
pub enum Incoming {
    /// `Notify` : la notification et l'identifiant déjà attribué.
    Notify {
        id: u32,
        replaces: bool,
        n: Notification,
        /// Clés d'action (`actions` alterne clé/libellé) ; `default` est
        /// l'action déclenchée par un clic sur la carte.
        actions: Vec<String>,
    },
    /// `CloseNotification` : fermeture demandée par l'émetteur.
    Close { id: u32 },
}

/// État partagé avec le callback C de sd-bus.
struct Ctx {
    incoming: Mutex<Vec<Incoming>>,
    next_id: AtomicU32,
    /// Actions connues par identifiant, pour émettre `ActionInvoked`.
    actions: Mutex<Vec<(u32, Vec<String>)>>,
}

impl Ctx {
    fn alloc_id(&self, replaces: u32) -> u32 {
        if replaces != 0 {
            return replaces;
        }
        // 0 est réservé à « pas d'identifiant » par la spécification.
        self.next_id.fetch_add(1, Ordering::Relaxed).max(1)
    }

    fn remember_actions(&self, id: u32, actions: &[String]) {
        let mut list = self.actions.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|(i, _)| *i != id);
        if !actions.is_empty() {
            list.push((id, actions.to_vec()));
        }
    }

    fn take_action(&self, id: u32) -> Option<String> {
        let mut list = self.actions.lock().unwrap_or_else(|e| e.into_inner());
        let pos = list.iter().position(|(i, _)| *i == id)?;
        let (_, actions) = list.remove(pos);
        actions
            .iter()
            .find(|a| a.as_str() == "default")
            .or_else(|| actions.first())
            .cloned()
    }

    fn forget(&self, id: u32) {
        let mut list = self.actions.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|(i, _)| *i != id);
    }
}

// ------------------------------------------------------------------ serveur

/// Serveur D-Bus du démon. `Err` n'est pas fatal : un autre démon (mako)
/// peut tenir le nom, ou la session peut ne pas avoir de bus — YN1 reste
/// alors le seul canal, exactement comme avant.
pub struct Server {
    bus: *mut SdBus,
    _slot: *mut SdBusSlot,
    ctx: *mut Ctx,
}

// Le serveur n'est utilisé que par la boucle du démon (un seul thread) ;
// sd-bus protège lui-même ses structures. On déclare donc le pointeur
// envoyable pour pouvoir le ranger dans l'état du démon.
unsafe impl Send for Server {}

impl Server {
    /// Ouvre le bus de session et prend le nom `org.freedesktop.Notifications`.
    pub fn install() -> Result<Server, String> {
        // SAFETY : chaque appel est vérifié ; le contexte est une Box dont
        // le pointeur ne bouge plus une fois passé au callback.
        unsafe {
            let mut bus: *mut SdBus = std::ptr::null_mut();
            let r = sd_bus_open_user(&mut bus);
            if r < 0 || bus.is_null() {
                return Err(format!("bus de session indisponible (sd_bus_open_user = {r})"));
            }
            let name = cs(BUS_NAME);
            let r = sd_bus_request_name(bus, name.as_ptr(), 0);
            if r < 0 {
                sd_bus_unref(bus);
                return Err(format!("nom {BUS_NAME} déjà tenu (rc = {r})"));
            }
            let ctx = Box::into_raw(Box::new(Ctx {
                incoming: Mutex::new(Vec::new()),
                next_id: AtomicU32::new(1),
                actions: Mutex::new(Vec::new()),
            }));
            let mut slot: *mut SdBusSlot = std::ptr::null_mut();
            let path = cs(OBJECT_PATH);
            let r = sd_bus_add_object(bus, &mut slot, path.as_ptr(), on_message, ctx.cast());
            if r < 0 {
                sd_bus_unref(bus);
                drop(Box::from_raw(ctx));
                return Err(format!("objet {OBJECT_PATH} refusé (rc = {r})"));
            }
            Ok(Server { bus, _slot: slot, ctx })
        }
    }

    /// Descripteur à surveiller en lecture dans la boucle `poll`.
    pub fn fd(&self) -> c_int {
        // SAFETY : `bus` est vivant tant que `Server` existe.
        unsafe { sd_bus_get_fd(self.bus) }
    }

    /// Traite les messages en attente ; rend le nombre de messages traités.
    pub fn process(&mut self) -> i32 {
        let mut n = 0;
        loop {
            let mut msg: *mut SdBusMessage = std::ptr::null_mut();
            // SAFETY : bus vivant ; `msg` reçoit un message à libérer.
            let r = unsafe { sd_bus_process(self.bus, &mut msg) };
            if !msg.is_null() {
                // SAFETY : message rendu par sd_bus_process, non emprunté.
                unsafe { sd_bus_message_unref(msg) };
            }
            if r <= 0 {
                break;
            }
            n += 1;
        }
        // SAFETY : bus vivant ; l'échec de flush est sans conséquence ici.
        unsafe { sd_bus_flush(self.bus) };
        n
    }

    /// Vide la file des appels reçus depuis le dernier tour.
    pub fn drain(&self) -> Vec<Incoming> {
        // SAFETY : `ctx` vit aussi longtemps que `self`.
        let ctx = unsafe { &*self.ctx };
        let mut q = ctx.incoming.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *q)
    }

    /// Alloue un identifiant pour une notification arrivée par YN1, afin que
    /// les deux canaux partagent le même espace (sinon `CloseNotification`
    /// et les signaux viseraient un autre identifiant).
    pub fn alloc_id(&self) -> u32 {
        // SAFETY : `ctx` vivant.
        unsafe { &*self.ctx }.alloc_id(0)
    }

    /// `NotificationClosed` (raison 1 = expiration, 2 = fermeture locale,
    /// 3 = `CloseNotification`).
    pub fn emit_closed(&mut self, id: u32, reason: u32) {
        // SAFETY : `ctx` vivant ; l'action mémorisée est retirée.
        unsafe { &*self.ctx }.forget(id);
        self.emit("NotificationClosed", |m| {
            // SAFETY : `m` est le message neuf construit par emit.
            unsafe { sd_bus_message_append(m, cs("uu").as_ptr(), id, reason) }
        });
    }

    /// `ActionInvoked` avec la clé effectivement déclenchée.
    pub fn emit_action(&mut self, id: u32, key: &str) {
        let key = cs(key);
        self.emit("ActionInvoked", |m| {
            // SAFETY : `m` est le message neuf construit par emit.
            unsafe { sd_bus_message_append(m, cs("us").as_ptr(), id, key.as_ptr()) }
        });
    }

    /// Action à déclencher au clic, si l'émetteur en a fourni une.
    pub fn action_for(&self, id: u32) -> Option<String> {
        // SAFETY : `ctx` vivant.
        unsafe { &*self.ctx }.take_action(id)
    }

    fn emit(&mut self, member: &str, fill: impl FnOnce(*mut SdBusMessage) -> c_int) {
        let mut msg: *mut SdBusMessage = std::ptr::null_mut();
        let path = cs(OBJECT_PATH);
        let iface = cs(BUS_NAME);
        let member_c = cs(member);
        // SAFETY : bus vivant ; le message est libéré après envoi.
        unsafe {
            let r = sd_bus_message_new_signal(
                self.bus,
                &mut msg,
                path.as_ptr(),
                iface.as_ptr(),
                member_c.as_ptr(),
            );
            if r < 0 || msg.is_null() {
                eprintln!("dbus : signal {member} non construit ({r})");
                return;
            }
            let fr = fill(msg);
            let sr = sd_bus_send(self.bus, msg, std::ptr::null_mut());
            // Sans flush, un signal peut rester dans la file d'écriture
            // jusqu'au prochain message entrant : la boucle ne surveille que
            // POLLIN.
            let _ = sd_bus_flush(self.bus);
            if fr < 0 || sr < 0 {
                eprintln!("dbus : signal {member} non envoyé (append={fr}, send={sr})");
            }
            sd_bus_message_unref(msg);
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // SAFETY : `bus` et `ctx` sont uniques et vivants ; le nom est rendu
        // par la fermeture du bus, les slots sont enfants du bus.
        unsafe {
            if !self.bus.is_null() {
                sd_bus_unref(self.bus);
            }
            if !self.ctx.is_null() {
                drop(Box::from_raw(self.ctx));
            }
        }
    }
}

// ------------------------------------------------------------- callback C

/// Traduit un appel D-Bus en [`Incoming`] et répond immédiatement (le démon
/// est monotâche : la réponse ne peut pas attendre son tour de boucle).
unsafe extern "C" fn on_message(
    m: *mut SdBusMessage,
    userdata: *mut c_void,
    _error: *mut SdBusError,
) -> c_int {
    if m.is_null() || userdata.is_null() {
        return -22; // -EINVAL
    }
    // SAFETY : `ctx` est la Box allouée par `install`, vivante jusqu'au drop.
    let ctx = unsafe { &*(userdata as *const Ctx) };
    let iface = as_cstr(unsafe { sd_bus_message_get_interface(m) });
    let member = as_cstr(unsafe { sd_bus_message_get_member(m) });

    if iface == "org.freedesktop.DBus.Introspectable" && member == "Introspect" {
        let xml = cs(INTROSPECT_XML);
        // SAFETY : `m` est l'appel reçu, non emprunté.
        let r = unsafe { sd_bus_reply_method_return(m, cs("s").as_ptr(), xml.as_ptr()) };
        return if r < 0 { r } else { 1 };
    }
    if iface == "org.freedesktop.DBus.Peer" && member == "Ping" {
        // SAFETY : idem.
        let r = unsafe { sd_bus_reply_method_return(m, std::ptr::null()) };
        return if r < 0 { r } else { 1 };
    }
    if iface != BUS_NAME {
        return unsafe { unknown(m, &iface, &member) };
    }

    match member.as_str() {
        "GetCapabilities" => unsafe { reply_capabilities(m) },
        "GetServerInformation" => unsafe { reply_server_information(m) },
        "Notify" => unsafe { handle_notify(m, ctx) },
        "CloseNotification" => unsafe { handle_close(m, ctx) },
        _ => unsafe { unknown(m, &iface, &member) },
    }
}

unsafe fn unknown(m: *mut SdBusMessage, iface: &str, member: &str) -> c_int {
    let name = cs("org.freedesktop.DBus.Error.UnknownMethod");
    let fmt = cs("méthode inconnue : %s.%s");
    let i = cs(iface);
    let meth = cs(member);
    // SAFETY : `m` est l'appel reçu ; les CString vivent jusqu'à l'appel.
    let r = unsafe {
        sd_bus_reply_method_errorf(m, name.as_ptr(), fmt.as_ptr(), i.as_ptr(), meth.as_ptr())
    };
    if r < 0 {
        r
    } else {
        1
    }
}

unsafe fn reply_capabilities(m: *mut SdBusMessage) -> c_int {
    let mut ret: *mut SdBusMessage = std::ptr::null_mut();
    // SAFETY : `m` est l'appel reçu ; `ret` est libéré avant retour.
    unsafe {
        let r = sd_bus_message_new_method_return(m, &mut ret);
        if r < 0 || ret.is_null() {
            return if r < 0 { r } else { -12 };
        }
        let mut rc = sd_bus_message_open_container(ret, TYPE_ARRAY as c_char, cs("s").as_ptr());
        // Capacités réellement tenues : corps texte, et actions invoquées au
        // clic (l'action « default » est déclenchée, comme le veut la spec).
        // Ni body-markup ni icon-static ne sont annoncés : ils ne sont pas rendus.
        for cap in ["body", "actions"] {
            if rc >= 0 {
                let c = cs(cap);
                rc = sd_bus_message_append(ret, cs("s").as_ptr(), c.as_ptr());
            }
        }
        if rc >= 0 {
            rc = sd_bus_message_close_container(ret);
        }
        if rc >= 0 {
            // La réponse est rattachée au bus de l'appel : `sd_bus_send`
            // avec un bus nul est licite pour un message déjà lié.
            rc = sd_bus_send(std::ptr::null_mut(), ret, std::ptr::null_mut());
        }
        sd_bus_message_unref(ret);
        if rc < 0 {
            rc
        } else {
            1
        }
    }
}

unsafe fn reply_server_information(m: *mut SdBusMessage) -> c_int {
    let name = cs("YAOR Notifications");
    let vendor = cs("YAOR");
    let version = cs(env!("CARGO_PKG_VERSION"));
    let spec = cs("1.2");
    // SAFETY : `m` est l'appel reçu ; les CString vivent jusqu'à l'appel.
    let r = unsafe {
        sd_bus_reply_method_return(
            m,
            cs("ssss").as_ptr(),
            name.as_ptr(),
            vendor.as_ptr(),
            version.as_ptr(),
            spec.as_ptr(),
        )
    };
    if r < 0 {
        r
    } else {
        1
    }
}

unsafe fn handle_close(m: *mut SdBusMessage, ctx: &Ctx) -> c_int {
    let mut id: u32 = 0;
    // SAFETY : `m` est l'appel reçu ; `id` est une u32 valide.
    if unsafe { sd_bus_message_read(m, cs("u").as_ptr(), &mut id as *mut u32) } < 0 {
        return -22;
    }
    ctx.incoming
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Incoming::Close { id });
    // SAFETY : idem ; réponse vide.
    let r = unsafe { sd_bus_reply_method_return(m, std::ptr::null()) };
    if r < 0 {
        r
    } else {
        1
    }
}

unsafe fn handle_notify(m: *mut SdBusMessage, ctx: &Ctx) -> c_int {
    let mut app: *const c_char = std::ptr::null();
    let mut replaces: u32 = 0;
    let mut _icon: *const c_char = std::ptr::null();
    let mut summary: *const c_char = std::ptr::null();
    let mut body: *const c_char = std::ptr::null();
    // SAFETY : `m` est l'appel reçu ; pointeurs et u32 valides.
    let r = unsafe {
        sd_bus_message_read(
            m,
            cs("susss").as_ptr(),
            &mut app as *mut *const c_char,
            &mut replaces as *mut u32,
            &mut _icon as *mut *const c_char,
            &mut summary as *mut *const c_char,
            &mut body as *mut *const c_char,
        )
    };
    if r < 0 {
        return r;
    }

    // `as` : clés d'action aux indices pairs.
    let mut actions: Vec<String> = Vec::new();
    // SAFETY : `m` est positionné après les cinq premiers champs.
    let mut rc = unsafe { sd_bus_message_enter_container(m, TYPE_ARRAY as c_char, cs("s").as_ptr()) };
    if rc > 0 {
        let mut i = 0usize;
        // SAFETY : lecture séquentielle tant qu'il reste un élément.
        while unsafe { sd_bus_message_at_end(m, 0) } == 0 {
            let mut s: *const c_char = std::ptr::null();
            let rr = unsafe { sd_bus_message_read(m, cs("s").as_ptr(), &mut s as *mut *const c_char) };
            if rr <= 0 {
                break;
            }
            if i % 2 == 0 {
                actions.push(as_cstr(s));
            }
            i += 1;
        }
        // SAFETY : on referme le conteneur ouvert.
        rc = unsafe { sd_bus_message_exit_container(m) };
        if rc < 0 {
            return rc;
        }
    } else if rc < 0 {
        return rc;
    }

    // `a{sv}` : on ne retient que ce que le rendu sait utiliser.
    let mut urgency = Urgency::Normal;
    // SAFETY : conteneur suivant de la signature.
    let mut rc = unsafe {
        sd_bus_message_enter_container(m, TYPE_ARRAY as c_char, cs("{sv}").as_ptr())
    };
    if rc > 0 {
        // SAFETY : parcours séquentiel du dictionnaire.
        while unsafe { sd_bus_message_at_end(m, 0) } == 0 {
            if unsafe {
                sd_bus_message_enter_container(m, TYPE_DICT_ENTRY as c_char, std::ptr::null())
            } <= 0
            {
                break;
            }
            let mut key: *const c_char = std::ptr::null();
            if unsafe {
                sd_bus_message_read(m, cs("s").as_ptr(), &mut key as *mut *const c_char)
            } <= 0
            {
                break;
            }
            let key = as_cstr(key);
            if unsafe {
                sd_bus_message_enter_container(m, TYPE_VARIANT as c_char, std::ptr::null())
            } <= 0
            {
                break;
            }
            let mut vt: c_char = 0;
            let mut vsig: *const c_char = std::ptr::null();
            if unsafe { sd_bus_message_peek_type(m, &mut vt, &mut vsig) } <= 0 {
                break;
            }
            match (key.as_str(), vt as u8) {
                ("urgency", TYPE_BYTE) => {
                    let mut v: u8 = 1;
                    if unsafe { sd_bus_message_read(m, cs("y").as_ptr(), &mut v as *mut u8) } > 0 {
                        urgency = match v {
                            0 => Urgency::Low,
                            2 => Urgency::Critical,
                            _ => Urgency::Normal,
                        };
                    }
                }
                ("urgency", TYPE_STRING) => {
                    let mut v: *const c_char = std::ptr::null();
                    if unsafe {
                        sd_bus_message_read(m, cs("s").as_ptr(), &mut v as *mut *const c_char)
                    } > 0
                    {
                        if let Some(u) = Urgency::parse(&as_cstr(v)) {
                            urgency = u;
                        }
                    }
                }
                _ => {
                    let _ = unsafe { sd_bus_message_skip(m, std::ptr::null()) };
                }
            }
            let _ = unsafe { sd_bus_message_exit_container(m) }; // variante
            if unsafe { sd_bus_message_exit_container(m) } <= 0 {
                break; // entrée de dictionnaire
            }
        }
        // SAFETY : on referme le dictionnaire.
        rc = unsafe { sd_bus_message_exit_container(m) };
        if rc < 0 {
            return rc;
        }
    } else if rc < 0 {
        return rc;
    }

    let mut timeout: i32 = -1;
    let _ = unsafe { sd_bus_message_read(m, cs("i").as_ptr(), &mut timeout as *mut i32) };

    // -1 = défaut du serveur ; 0 = ne jamais expirer (49 jours ≈ jamais).
    let timeout_ms = match timeout {
        t if t < 0 => 0,
        0 => u32::MAX,
        t => t as u32,
    };

    let id = ctx.alloc_id(replaces);
    ctx.remember_actions(id, &actions);
    let mut n = Notification::new(&as_cstr(app), &as_cstr(summary), &as_cstr(body));
    n.urgency = urgency;
    n.timeout_ms = timeout_ms;
    n.id = id as u64;
    ctx.incoming
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Incoming::Notify { id, replaces: replaces != 0, n, actions });

    // SAFETY : idem ; la réponse rend l'identifiant attribué.
    let r = unsafe { sd_bus_reply_method_return(m, cs("u").as_ptr(), id) };
    if r < 0 {
        r
    } else {
        1
    }
}

// ------------------------------------------------------------------ client

/// Envoie une notification par le bus standard. Utilisé par `yaor-notify`
/// avec repli YN1 : si le nom n'a pas de propriétaire (pas de bus, démon
/// absent), l'appel échoue et le CLI reprend le socket.
pub fn notify(n: &Notification) -> Result<(), String> {
    // SAFETY : connexion et message ouverts puis fermés dans la fonction ;
    // toute construction échouée libère ce qui l'a été avant de rendre l'erreur.
    unsafe {
        let mut bus: *mut SdBus = std::ptr::null_mut();
        let r = sd_bus_open_user(&mut bus);
        if r < 0 || bus.is_null() {
            return Err(format!("bus de session indisponible ({r})"));
        }
        // Ne jamais réveiller un service activable (mako non lancé) : la
        // présence d'un propriétaire est vérifiée sans activation. Sinon le
        // CLI retombe sur YN1, seul canal que le démon écoute toujours.
        if !name_has_owner(bus, BUS_NAME) {
            sd_bus_unref(bus);
            return Err(format!("{BUS_NAME} sans propriétaire"));
        }
        let mut msg: *mut SdBusMessage = std::ptr::null_mut();
        let r = sd_bus_message_new_method_call(
            bus,
            &mut msg,
            cs(BUS_NAME).as_ptr(),
            cs(OBJECT_PATH).as_ptr(),
            cs(BUS_NAME).as_ptr(),
            cs("Notify").as_ptr(),
        );
        if r < 0 || msg.is_null() {
            sd_bus_unref(bus);
            return Err(format!("construction de l'appel impossible ({r})"));
        }
        let res = fill_and_call_notify(bus, msg, n);
        sd_bus_message_unref(msg);
        sd_bus_unref(bus);
        res
    }
}

unsafe fn fill_and_call_notify(
    bus: *mut SdBus,
    msg: *mut SdBusMessage,
    n: &Notification,
) -> Result<(), String> {
    let app = cs(&n.app);
    let icon = cs("");
    let title = cs(&n.title);
    let body = cs(&n.body);
    // SAFETY : `msg` est un appel Notify neuf.
    unsafe {
        if sd_bus_message_append(
            msg,
            cs("susss").as_ptr(),
            app.as_ptr(),
            0u32,
            icon.as_ptr(),
            title.as_ptr(),
            body.as_ptr(),
        ) < 0
        {
            return Err("arguments Notify refusés".into());
        }
        if sd_bus_message_open_container(msg, TYPE_ARRAY as c_char, cs("s").as_ptr()) < 0
            || sd_bus_message_close_container(msg) < 0
        {
            return Err("liste d'actions vide refusée".into());
        }
        if sd_bus_message_open_container(msg, TYPE_ARRAY as c_char, cs("{sv}").as_ptr()) < 0 {
            return Err("dictionnaire de hints refusé".into());
        }
        if n.urgency != Urgency::Normal {
            if !append_hint_byte(msg, "urgency", match n.urgency {
                Urgency::Low => 0,
                Urgency::Normal => 1,
                Urgency::Critical => 2,
            }) {
                return Err("urgence refusée".into());
            }
        }
        if n.timeout_ms != 0 {
            let ms: i32 = if n.timeout_ms == u32::MAX {
                0
            } else {
                n.timeout_ms.min(i32::MAX as u32) as i32
            };
            if !append_hint_i32(msg, "expire_timeout", ms) {
                return Err("délai refusé".into());
            }
        }
        if sd_bus_message_close_container(msg) < 0 {
            return Err("hints non refermés".into());
        }
        let timeout: i32 = match n.timeout_ms {
            0 => -1,
            u32::MAX => 0,
            t => t.min(i32::MAX as u32) as i32,
        };
        if sd_bus_message_append(msg, cs("i").as_ptr(), timeout) < 0 {
            return Err("délai final refusé".into());
        }
        let mut err = std::mem::MaybeUninit::<SdBusError>::zeroed().assume_init();
        let mut reply: *mut SdBusMessage = std::ptr::null_mut();
        let r = sd_bus_call(bus, msg, 5_000_000, &mut err, &mut reply);
        if !reply.is_null() {
            sd_bus_message_unref(reply);
        }
        if r < 0 {
            let name = as_cstr(err.name);
            let message = as_cstr(err.message);
            sd_bus_error_free(&mut err);
            return Err(format!("appel Notify refusé ({r}) : {name} : {message}"));
        }
        Ok(())
    }
}

/// Ajoute une entrée `"clé": <y>` au dictionnaire `a{sv}` ouvert.
unsafe fn append_hint_byte(msg: *mut SdBusMessage, key: &str, value: u8) -> bool {
    let key = cs(key);
    // SAFETY : le dictionnaire est ouvert sur `msg`.
    unsafe {
        sd_bus_message_open_container(msg, TYPE_DICT_ENTRY as c_char, cs("sv").as_ptr()) >= 0
            && sd_bus_message_append(msg, cs("s").as_ptr(), key.as_ptr()) >= 0
            && sd_bus_message_open_container(msg, TYPE_VARIANT as c_char, cs("y").as_ptr()) >= 0
            && sd_bus_message_append(msg, cs("y").as_ptr(), value as std::ffi::c_uint) >= 0
            && sd_bus_message_close_container(msg) >= 0
            && sd_bus_message_close_container(msg) >= 0
    }
}

/// Ajoute une entrée `"clé": <i>` au dictionnaire `a{sv}` ouvert.
unsafe fn append_hint_i32(msg: *mut SdBusMessage, key: &str, value: i32) -> bool {
    let key = cs(key);
    // SAFETY : le dictionnaire est ouvert sur `msg`.
    unsafe {
        sd_bus_message_open_container(msg, TYPE_DICT_ENTRY as c_char, cs("sv").as_ptr()) >= 0
            && sd_bus_message_append(msg, cs("s").as_ptr(), key.as_ptr()) >= 0
            && sd_bus_message_open_container(msg, TYPE_VARIANT as c_char, cs("i").as_ptr()) >= 0
            && sd_bus_message_append(msg, cs("i").as_ptr(), value) >= 0
            && sd_bus_message_close_container(msg) >= 0
            && sd_bus_message_close_container(msg) >= 0
    }
}

/// `true` si un propriétaire tient déjà `org.freedesktop.Notifications`.
pub fn service_available() -> bool {
    // SAFETY : connexion libérée avant retour ; `NameHasOwner` ne déclenche
    // aucune activation de service.
    unsafe {
        let mut bus: *mut SdBus = std::ptr::null_mut();
        if sd_bus_open_user(&mut bus) < 0 || bus.is_null() {
            return false;
        }
        let ok = name_has_owner(bus, BUS_NAME);
        sd_bus_unref(bus);
        ok
    }
}

/// `true` si `name` a un propriétaire sur le bus. Interroge le démon de bus
/// (`org.freedesktop.DBus.NameHasOwner`), donc **sans** démarrer un service
/// activable.
unsafe fn name_has_owner(bus: *mut SdBus, name: &str) -> bool {
    let mut msg: *mut SdBusMessage = std::ptr::null_mut();
    // SAFETY : `bus` vivant ; message et réponse libérés avant retour.
    unsafe {
        let r = sd_bus_message_new_method_call(
            bus,
            &mut msg,
            cs("org.freedesktop.DBus").as_ptr(),
            cs("/org/freedesktop/DBus").as_ptr(),
            cs("org.freedesktop.DBus").as_ptr(),
            cs("NameHasOwner").as_ptr(),
        );
        if r < 0 || msg.is_null() {
            return false;
        }
        let wanted = cs(name);
        if sd_bus_message_append(msg, cs("s").as_ptr(), wanted.as_ptr()) < 0 {
            sd_bus_message_unref(msg);
            return false;
        }
        let mut err = std::mem::MaybeUninit::<SdBusError>::zeroed().assume_init();
        let mut reply: *mut SdBusMessage = std::ptr::null_mut();
        let mut owned: c_int = 0;
        let r = sd_bus_call(bus, msg, 2_000_000, &mut err, &mut reply);
        let ok = r >= 0
            && !reply.is_null()
            && sd_bus_message_read(reply, cs("b").as_ptr(), &mut owned as *mut c_int) > 0
            && owned != 0;
        if !reply.is_null() {
            sd_bus_message_unref(reply);
        }
        if r < 0 {
            sd_bus_error_free(&mut err);
        }
        sd_bus_message_unref(msg);
        ok
    }
}

const INTROSPECT_XML: &str = r#"<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
  <interface name="org.freedesktop.Notifications">
    <method name="GetCapabilities">
      <arg name="capabilities" type="as" direction="out"/>
    </method>
    <method name="Notify">
      <arg name="app_name" type="s" direction="in"/>
      <arg name="replaces_id" type="u" direction="in"/>
      <arg name="app_icon" type="s" direction="in"/>
      <arg name="summary" type="s" direction="in"/>
      <arg name="body" type="s" direction="in"/>
      <arg name="actions" type="as" direction="in"/>
      <arg name="hints" type="a{sv}" direction="in"/>
      <arg name="expire_timeout" type="i" direction="in"/>
      <arg name="id" type="u" direction="out"/>
    </method>
    <method name="CloseNotification">
      <arg name="id" type="u" direction="in"/>
    </method>
    <method name="GetServerInformation">
      <arg name="name" type="s" direction="out"/>
      <arg name="vendor" type="s" direction="out"/>
      <arg name="version" type="s" direction="out"/>
      <arg name="spec_version" type="s" direction="out"/>
    </method>
    <signal name="NotificationClosed">
      <arg name="id" type="u"/>
      <arg name="reason" type="u"/>
    </signal>
    <signal name="ActionInvoked">
      <arg name="id" type="u"/>
      <arg name="action_key" type="s"/>
    </signal>
  </interface>
  <interface name="org.freedesktop.DBus.Introspectable">
    <method name="Introspect">
      <arg name="xml_data" type="s" direction="out"/>
    </method>
  </interface>
  <interface name="org.freedesktop.DBus.Peer">
    <method name="Ping"/>
  </interface>
</node>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiants_ne_reutilisent_jamais_zero() {
        let ctx = Ctx {
            incoming: Mutex::new(Vec::new()),
            next_id: AtomicU32::new(1),
            actions: Mutex::new(Vec::new()),
        };
        assert_eq!(ctx.alloc_id(0), 1);
        assert_eq!(ctx.alloc_id(0), 2);
        assert_eq!(ctx.alloc_id(77), 77);
        assert_eq!(ctx.alloc_id(0), 3);
    }

    #[test]
    fn action_par_defaut_prioritaire() {
        let ctx = Ctx {
            incoming: Mutex::new(Vec::new()),
            next_id: AtomicU32::new(1),
            actions: Mutex::new(Vec::new()),
        };
        ctx.remember_actions(4, &["ouvrir".into(), "Ouvrir".into()]);
        assert_eq!(ctx.take_action(4).as_deref(), Some("ouvrir"));
        assert!(ctx.take_action(4).is_none(), "l'action ne doit servir qu'une fois");

        ctx.remember_actions(5, &["default".into(), "Ouvrir".into(), "annuler".into(), "Annuler".into()]);
        assert_eq!(ctx.take_action(5).as_deref(), Some("default"));
    }

    #[test]
    fn constantes_de_raison_conformes() {
        assert_eq!(REASON_EXPIRED, 1);
        assert_eq!(REASON_DISMISSED, 2);
        assert_eq!(REASON_CLOSED, 3);
    }
}
