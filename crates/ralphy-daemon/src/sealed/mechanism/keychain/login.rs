//! The calls to the login keychain. The item is open to any program of the account: with the
//! default access list, each update of Ralphy would ask the person for a permission (measured on
//! macOS 12.7.6, `docs/research/sealed-secrets-spike-0109.md`).

#![expect(unsafe_code, reason = "FFI: the access list of a keychain item")]

use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, PoisonError};

use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFType, OSStatus, TCFType, ToVoid};
use core_foundation::data::CFData;
use core_foundation::dictionary::CFMutableDictionary;
use core_foundation::string::{CFString, CFStringRef};
use security_framework::base::{Error, Result};
use security_framework::item::{
    ItemAddOptions, ItemAddValue, ItemClass, ItemSearchOptions, Location, SearchResult,
};
use security_framework::os::macos::access::SecAccess;
use security_framework::os::macos::keychain::SecKeychain;
use zeroize::Zeroizing;

use super::NOT_FOUND;

/// The service of the item. It is in the keychain of each Mac: it never changes.
#[cfg(not(test))]
const SERVICE: &str = "ralphy store key";
/// A test leaves the items of the person alone.
#[cfg(test)]
const SERVICE: &str = "ralphy store key (test)";

type SecAccessRef = <SecAccess as TCFType>::Ref;

// `security-framework` 3.7.0 does not bind these.
#[link(name = "Security", kind = "framework")]
extern "C" {
    static kSecAttrAccess: CFStringRef;
    static kSecACLAuthorizationDecrypt: CFStringRef;

    fn SecAccessCreate(
        descriptor: CFStringRef,
        trusted: CFArrayRef,
        access: *mut SecAccessRef,
    ) -> OSStatus;
    fn SecAccessCopyMatchingACLList(access: SecAccessRef, tag: CFStringRef) -> CFArrayRef;
    fn SecACLSetContents(
        acl: *const c_void,
        applications: CFArrayRef,
        description: CFStringRef,
        prompt: u16,
    ) -> OSStatus;
}

pub(super) fn add(account: &str, key: &[u8]) -> std::result::Result<(), i32> {
    asked(|keychain| {
        let mut item = ItemAddOptions::new(ItemAddValue::Data {
            class: ItemClass::generic_password(),
            data: CFData::from_buffer(key),
        });
        item.set_service(SERVICE)
            .set_account_name(account)
            .set_location(Location::FileKeychain(keychain));
        add_open_to_any_program(&item)
    })
}

pub(super) fn read(account: &str) -> std::result::Result<Zeroizing<Vec<u8>>, i32> {
    asked(|keychain| {
        let found = item_of(account, keychain).load_data(true).search()?;
        let key = found.into_iter().find_map(|found| match found {
            SearchResult::Data(key) => Some(Zeroizing::new(key)),
            SearchResult::Ref(_) | SearchResult::Dict(_) | SearchResult::Other => None,
        });
        key.ok_or(Error::from_code(NOT_FOUND))
    })
}

pub(super) fn delete(account: &str) -> std::result::Result<(), i32> {
    asked(|keychain| item_of(account, keychain).delete())
}

fn item_of(account: &str, keychain: SecKeychain) -> ItemSearchOptions {
    let mut item = ItemSearchOptions::new();
    item.class(ItemClass::generic_password())
        .keychains(&[keychain])
        .service(SERVICE)
        .account(account);
    item
}

/// Runs `ask` on the login keychain with no dialog: one that needs the person fails with a
/// status. The setting is of the whole process, so one call runs at a time: the end of another
/// one would allow the dialogs again.
fn asked<T>(ask: impl FnOnce(SecKeychain) -> Result<T>) -> std::result::Result<T, i32> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let answer = SecKeychain::disable_user_interaction().and_then(|_no_dialog| {
        let path = login_keychain().ok_or(Error::from_code(super::NO_DEFAULT_KEYCHAIN))?;
        ask(SecKeychain::open(path)?)
    });
    answer.map_err(Error::code)
}

fn login_keychain() -> Option<PathBuf> {
    let dirs = directories::BaseDirs::new()?;
    Some(dirs.home_dir().join("Library/Keychains/login.keychain-db"))
}

/// Adds `item` with an access list that lets any program of the account read it.
#[expect(
    deprecated,
    reason = "`ItemAddOptions::add` has no field for the access list of the item"
)]
fn add_open_to_any_program(item: &ItemAddOptions) -> Result<()> {
    let access = open_access()?;
    let mut item = CFMutableDictionary::from(&item.to_dictionary());
    // SAFETY: the key is a constant string of the framework, which lives as long as the process.
    // The dictionary retains `access`.
    let key = unsafe { kSecAttrAccess };
    item.add(&key.to_void(), &access.to_void());
    security_framework::item::add_item(item.to_immutable())
}

/// An access list whose permission to decrypt names no program, so each one has it.
fn open_access() -> Result<SecAccess> {
    let name = CFString::from_static_string(SERVICE);
    let nobody = CFArray::<CFType>::from_CFTypes(&[]);
    let mut access: SecAccessRef = null_mut();
    // SAFETY: `name` and `nobody` live through the call, and `access` is a valid out pointer.
    let status = unsafe {
        SecAccessCreate(
            name.as_concrete_TypeRef(),
            nobody.as_concrete_TypeRef(),
            &raw mut access,
        )
    };
    done(status)?;
    if access.is_null() {
        return Err(Error::from_code(super::REFUSED));
    }
    // SAFETY: the call above made the object and gave this function its only reference, which
    // the wrapper releases.
    let access = unsafe { SecAccess::wrap_under_create_rule(access) };

    // SAFETY: `access` is a live object, and the tag is a constant string of the framework.
    let lists = unsafe {
        SecAccessCopyMatchingACLList(access.as_concrete_TypeRef(), kSecACLAuthorizationDecrypt)
    };
    if lists.is_null() {
        return Err(Error::from_code(super::REFUSED));
    }
    // SAFETY: a "copy" call gives this function one reference to the array, which the wrapper
    // releases. Its elements are objects of the framework.
    let lists = unsafe { CFArray::<CFType>::wrap_under_create_rule(lists) };
    for list in &lists {
        // SAFETY: `list` is an access list that the array keeps alive. No array of programs
        // means any program, and 0 asks for no password.
        let status = unsafe {
            SecACLSetContents(list.as_CFTypeRef(), null(), name.as_concrete_TypeRef(), 0)
        };
        done(status)?;
    }
    Ok(access)
}

fn done(status: OSStatus) -> Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(Error::from_code(status))
    }
}
