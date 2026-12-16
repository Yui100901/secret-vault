//! Native-only bridge to the owning activity. Never serialize the random
//! device secret or a camera payload into a Tauri plugin command/response.
use super::{AppHandle, Error, Manager, Result, Zeroizing};
use jni::{
    objects::{JByteArray, JObject, JValue},
    sys::jbyteArray,
    JNIEnv,
};
use std::{
    ptr,
    sync::{
        atomic::{AtomicI64, Ordering},
        mpsc, Mutex,
    },
    time::Duration,
};

struct Pending {
    ticket: i64,
    reply: mpsc::Sender<Result<Zeroizing<String>>>,
}

static NEXT: AtomicI64 = AtomicI64::new(1);
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

// No native session or pending mutex may be held while waiting for the UI.
fn post(
    app: &AppHandle,
    task: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<()> + Send + 'static,
    failed: impl FnOnce() + Send + 'static,
) -> Result<()> {
    app.get_webview_window("main")
        .ok_or(Error::Locked)?
        .with_webview(move |webview| {
            webview.jni_handle().exec(move |env, activity, _| {
                if activity.is_null() || env.with_local_frame(8, |env| task(env, activity)).is_err()
                {
                    let _ = env.exception_clear();
                    failed();
                }
            });
        })
        .map_err(|_| Error::Locked)
}

pub(crate) fn device_status(app: &AppHandle) -> &'static str {
    let (tx, rx) = mpsc::channel();
    let _ = post(
        app,
        move |env, activity| {
            let status = env
                .call_method(activity, "vaultDeviceStatus", "()I", &[])?
                .i()?;
            let _ = tx.send(status);
            Ok(())
        },
        || {},
    );
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(0) => "available",
        Ok(1) => "unsupported",
        Ok(7) => "notEnrolled",
        _ => "unavailable",
    }
}

fn take(ticket: i64) -> Option<Pending> {
    let mut slot = PENDING.lock().ok()?;
    slot.take_if(|request| request.ticket == ticket)
}

fn cancel_ticket(app: &AppHandle, ticket: i64) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _ = post(
            &app,
            move |env, activity| {
                env.call_method(
                    activity,
                    "vaultDeviceCancel",
                    "(J)V",
                    &[JValue::Long(ticket)],
                )?;
                Ok(())
            },
            || {},
        );
    });
}

pub(crate) fn cancel_activities(app: &AppHandle) {
    let pending = PENDING.lock().ok().and_then(|mut slot| slot.take());
    if let Some(request) = pending {
        let _ = request.reply.send(Err(Error::Locked));
        cancel_ticket(app, request.ticket);
    }
}

fn request(app: &AppHandle, action: i32, id: &str, input: &str) -> Result<Zeroizing<String>> {
    if input.len() > 16 * 1024 || id.len() > 128 {
        return Err(Error::Invalid);
    }
    let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
    let (reply, rx) = mpsc::channel();
    {
        let mut slot = PENDING.lock().map_err(|_| Error::Io)?;
        if slot.is_some() {
            return Err(Error::FileBusy);
        }
        *slot = Some(Pending { ticket, reply });
    }
    let id = id.to_owned();
    let input = Zeroizing::new(input.as_bytes().to_vec());
    let dispatched = post(
        app,
        move |env, activity| {
            if !PENDING
                .lock()
                .is_ok_and(|slot| slot.as_ref().is_some_and(|p| p.ticket == ticket))
            {
                return Ok(());
            }
            let alias = env.new_string(id)?;
            let bytes = env.byte_array_from_slice(&input)?;
            env.call_method(
                activity,
                "vaultDeviceStart",
                "(JILjava/lang/String;[B)V",
                &[
                    JValue::Long(ticket),
                    JValue::Int(action),
                    JValue::Object(&alias),
                    JValue::Object(&bytes),
                ],
            )?;
            Ok(())
        },
        move || {
            if let Some(pending) = take(ticket) {
                let _ = pending.reply.send(Err(Error::Io));
            }
        },
    );
    if let Err(err) = dispatched {
        take(ticket);
        return Err(err);
    }
    // The activity has a shorter elapsed-time deadline. Bound the worker too
    // if the activity or its main looper disappears before sending a result.
    rx.recv_timeout(Duration::from_secs(65))
        .unwrap_or_else(|_| {
            take(ticket);
            cancel_ticket(app, ticket);
            Err(Error::Cancelled)
        })
}

pub(crate) fn seal_device(app: &AppHandle, id: &str, input: &str) -> Result<String> {
    request(app, 1, id, input).map(|sealed| sealed.to_string())
}

pub(crate) fn open_device(app: &AppHandle, id: &str, sealed: &str) -> Result<Zeroizing<String>> {
    request(app, 2, id, sealed)
}

pub(crate) fn scan_camera(app: &AppHandle) -> Result<Zeroizing<String>> {
    request(app, 3, "", "")
}

pub(crate) fn remove_device(app: &AppHandle, id: &str) {
    let id = id.to_owned();
    let _ = post(
        app,
        move |env, activity| {
            let key = env.new_string(id)?;
            env.call_method(
                activity,
                "vaultDeviceRemove",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&key)],
            )?;
            Ok(())
        },
        || {},
    );
}

#[no_mangle]
pub extern "system" fn Java_com_yui100901_secretvault_MainActivity_nativeDeviceResult(
    env: JNIEnv,
    _: JObject,
    ticket: i64,
    status: i32,
    output: JByteArray,
) {
    let Some(request) = take(ticket) else { return };
    let result = match status {
        0 if !output.is_null() && matches!(env.get_array_length(&output), Ok(1..=16384)) => env
            .convert_byte_array(output)
            .map_err(|_| Error::Io)
            .and_then(|value| {
                let data = Zeroizing::new(value);
                std::str::from_utf8(&data)
                    .map(|s| Zeroizing::new(s.to_owned()))
                    .map_err(|_| Error::Invalid)
            }),
        0 | 2 => Err(Error::Invalid),
        1 | 8 => Err(Error::Unsupported),
        3 => Err(Error::Cancelled),
        4 => Err(Error::Locked),
        5 => Err(Error::Auth),
        6 => Err(Error::DeviceKeyInvalid),
        9 => Err(Error::Expired),
        10 => Err(Error::DeviceCooldown),
        11 => Err(Error::DeviceCredentialRequired),
        _ => Err(Error::Io),
    };
    let _ = request.reply.send(result);
}

#[no_mangle]
pub extern "system" fn Java_com_yui100901_secretvault_VaultScanner_nativeReadQr(
    env: JNIEnv,
    _: JObject,
    width: i32,
    height: i32,
    pixels: JByteArray,
) -> jbyteArray {
    let scanned = (|| {
        if !(21..=1280).contains(&width)
            || !(21..=1280).contains(&height)
            || env.get_array_length(&pixels).ok() != Some(width * height)
        {
            return Err(Error::Invalid);
        }
        let pixels = Zeroizing::new(env.convert_byte_array(pixels).map_err(|_| Error::Io)?);
        super::super::qr::frame_bytes(width as u32, height as u32, &pixels)
    })();
    // null = keep looking, empty = invalid/ambiguous, otherwise one QR code.
    let data = match scanned {
        Ok(None) => return ptr::null_mut(),
        Ok(Some(data)) => data,
        Err(_) => Zeroizing::new(Vec::new()),
    };
    env.byte_array_from_slice(&data)
        .map(|bytes| bytes.into_raw())
        .unwrap_or(ptr::null_mut())
}
