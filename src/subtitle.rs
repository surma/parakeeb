use jni::objects::{GlobalRef, JClass, JObject};
use jni::JNIEnv;
use once_cell::sync::Lazy;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use crate::engine;
use crate::streaming::{tail, CommittedText};

/// Characters of recent text shown in the subtitle overlay.
const SUBTITLE_CHARS: usize = 120;

/// The stream restarts after this much audio, so that its transcript does
/// not grow without bound during long sessions.
const MAX_STREAM_MS: i64 = 10 * 60 * 1000;

struct LiveSubtitleState {
    audio_tx: Sender<Vec<f32>>,
}

static LIVE_STATE: Lazy<Mutex<Option<LiveSubtitleState>>> = Lazy::new(|| Mutex::new(None));

#[no_mangle]
pub unsafe extern "system" fn Java_dev_surma_parakeeb_LiveSubtitleService_initNative(
    env: JNIEnv,
    _class: JClass,
    service: JObject,
) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    let vm = Arc::new(env.get_java_vm().expect("Failed to get JavaVM"));
    let service_ref = env.new_global_ref(&service).expect("Failed to ref service");

    let (audio_tx, audio_rx) = mpsc::channel();
    *LIVE_STATE.lock().unwrap() = Some(LiveSubtitleState { audio_tx });

    std::thread::spawn(move || run_worker(vm, service_ref, audio_rx));
}

fn show(env: &mut JNIEnv, service: &JObject, text: &str) {
    if let Ok(txt) = env.new_string(text) {
        let _ = env.call_method(
            service,
            "onSubtitleText",
            "(Ljava/lang/String;)V",
            &[(&txt).into()],
        );
    }
}

fn run_worker(vm: Arc<jni::JavaVM>, service_ref: GlobalRef, audio_rx: Receiver<Vec<f32>>) {
    let mut env = match vm.attach_current_thread() {
        Ok(e) => e,
        Err(e) => {
            log::error!("Subtitle worker failed to attach: {}", e);
            return;
        }
    };
    let service = service_ref.as_obj();

    if let Err(e) = engine::ensure_loaded(&mut env, service, false) {
        show(&mut env, service, &format!("Error: {}", e));
        return;
    }
    let mut session = match engine::new_session() {
        Ok(s) => s,
        Err(e) => {
            show(&mut env, service, &format!("Error: {}", e));
            return;
        }
    };

    loop {
        let mut stream = match engine::begin_stream(&mut session) {
            Ok(s) => s,
            Err(e) => {
                show(&mut env, service, &format!("Error: {}", e));
                return;
            }
        };
        let mut text = CommittedText::default();
        loop {
            // The service stopped.
            let Ok(pcm) = audio_rx.recv() else { return };
            let update = match stream.feed(&pcm) {
                Ok(u) => u,
                Err(e) => {
                    log::error!("Subtitle stream failed: {}", e);
                    break;
                }
            };
            if update.committed_changed && !text.update(&stream.text().committed).is_empty() {
                show(&mut env, service, tail(text.as_str(), SUBTITLE_CHARS));
            }
            if update.input_received_ms >= MAX_STREAM_MS {
                break;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "system" fn Java_dev_surma_parakeeb_LiveSubtitleService_cleanupNative(
    _env: JNIEnv,
    _class: JClass,
) {
    *LIVE_STATE.lock().unwrap() = None;
}

#[no_mangle]
pub unsafe extern "system" fn Java_dev_surma_parakeeb_LiveSubtitleService_pushAudio(
    env: JNIEnv,
    _class: JClass,
    data: jni::objects::JFloatArray,
    length: jni::sys::jint,
) {
    let guard = LIVE_STATE.lock().unwrap();
    if let Some(state) = guard.as_ref() {
        let mut input = vec![0.0f32; length as usize];
        if env.get_float_array_region(&data, 0, &mut input).is_ok() {
            let _ = state.audio_tx.send(input);
        }
    }
}
