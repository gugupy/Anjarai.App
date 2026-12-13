//! Secret connection fields live in the OS keychain, keyed by connection id + field.
//!
//! Service name is [`brand::APP_ID`]. Secrets saved before the rename (service
//! `my-app`) are moved to the new service the first time they are read.

use anyhow::Result;
use keyring::{Entry, Error};
use uuid::Uuid;

use crate::brand;

fn entry_in(service: &str, conn_id: Uuid, field: &str) -> Result<Entry> {
    Ok(Entry::new(service, &format!("{conn_id}/{field}"))?)
}

fn entry(conn_id: Uuid, field: &str) -> Result<Entry> {
    entry_in(brand::APP_ID, conn_id, field)
}

pub fn get(conn_id: Uuid, field: &str) -> Result<Option<String>> {
    match entry(conn_id, field)?.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(Error::NoEntry) => migrate_legacy(conn_id, field),
        Err(e) => Err(e.into()),
    }
}

/// Move a secret stored under the pre-rename service name, if there is one.
fn migrate_legacy(conn_id: Uuid, field: &str) -> Result<Option<String>> {
    let legacy = entry_in(brand::LEGACY_NAME, conn_id, field)?;
    match legacy.get_password() {
        Ok(v) => {
            set(conn_id, field, &v)?;
            let _ = legacy.delete_credential();
            Ok(Some(v))
        }
        Err(Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn set(conn_id: Uuid, field: &str, value: &str) -> Result<()> {
    Ok(entry(conn_id, field)?.set_password(value)?)
}

pub fn delete(conn_id: Uuid, field: &str) -> Result<()> {
    for service in [brand::APP_ID, brand::LEGACY_NAME] {
        match entry_in(service, conn_id, field)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
