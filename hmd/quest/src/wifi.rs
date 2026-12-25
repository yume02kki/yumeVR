//! Asks Android to keep the Wi-Fi awake while the app is on show.
//!
//! Left alone, the Quest's Wi-Fi naps between packets to save power. The router then holds
//! packets back until it wakes, and throws some away. Video comes late and with holes.
//!
//! Only Android's Java side can switch the naps off, so this file calls Java. The two unsafe
//! lines take pointers that Android itself handed to the app, the Java machine and the app's
//! own window. Both stay good for as long as the app runs.

use android_activity::AndroidApp;
use jni::objects::{Global, JObject};
use jni::{JValue, JavaVM, jni_sig, jni_str};

/// Android's number for "the least delay there is, while this app is on show".
const LEAST_DELAY: i32 = 4;

/// The Wi-Fi stays awake for as long as this is kept.
pub struct AwakeWifi {
    _lock: Global<JObject<'static>>,
}

pub fn keep_the_wifi_awake(app: &AndroidApp) -> jni::errors::Result<AwakeWifi> {
    // SAFETY: Android gave the app this pointer to its Java machine, which lives as long as it.
    let java = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let window = app.activity_as_ptr() as jni::sys::jobject;
    java.attach_current_thread(|java| {
        // SAFETY: Android keeps the app's window alive for as long as the app runs.
        let window = unsafe { java.as_cast_raw::<JObject>(&window)? };
        let wifi_name = java.new_string("wifi")?;
        let wifi = java
            .call_method(
                &window,
                jni_str!("getSystemService"),
                jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                &[JValue::Object(&wifi_name)],
            )?
            .l()?;
        let our_name = java.new_string("yumeVR")?;
        let lock = java
            .call_method(
                &wifi,
                jni_str!("createWifiLock"),
                jni_sig!("(ILjava/lang/String;)Landroid/net/wifi/WifiManager$WifiLock;"),
                &[JValue::Int(LEAST_DELAY), JValue::Object(&our_name)],
            )?
            .l()?;
        java.call_method(&lock, jni_str!("acquire"), jni_sig!("()V"), &[])?;
        Ok(AwakeWifi {
            _lock: java.new_global_ref(lock)?,
        })
    })
}
