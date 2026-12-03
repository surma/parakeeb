use once_cell::sync::Lazy;
use std::sync::{Arc, Condvar, Mutex};
use transcribe_cpp::{Model, RunOptions, Session, SessionOptions, Stream, StreamOptions};

use jni::objects::{GlobalRef, JObject};
use jni::JNIEnv;

use crate::assets;

/// CPU threads for inference. Phones have four or fewer fast cores; using the
/// efficiency cores as well makes ggml slower, not faster.
const N_THREADS: i32 = 4;

/// Holds the loaded model singleton.
static GLOBAL_MODEL: Lazy<Mutex<Option<Model>>> = Lazy::new(|| Mutex::new(None));

/// Loading coordination state + condvar for waiters.
static LOAD_STATE: Lazy<(Mutex<LoadState>, Condvar)> =
    Lazy::new(|| (Mutex::new(LoadState::Idle), Condvar::new()));

#[derive(Debug, Clone, PartialEq)]
enum LoadState {
    /// No load in progress
    Idle,
    /// A thread is currently loading the model
    Loading,
    /// Loading completed successfully
    Done,
    /// Loading failed
    Failed(String),
}

fn get_model() -> Option<Model> {
    GLOBAL_MODEL.lock().unwrap().clone()
}

/// Opens a new inference session on the loaded model.
pub fn new_session() -> Result<Session, String> {
    let model = get_model().ok_or_else(|| "model not loaded".to_string())?;
    model
        .session_with(&SessionOptions {
            n_threads: N_THREADS,
            ..Default::default()
        })
        .map_err(|e| e.to_string())
}

/// Begins a streaming transcription on `session`.
///
/// The model's default buffered-streaming window is (left, chunk, right) =
/// (5.6 s, 1.04 s, 1.04 s): the most accurate setting, with 2.08 s of
/// lookahead. Parakeet emits only final text, so all output arrives in
/// `StreamText::committed`, which only grows.
pub fn begin_stream(session: &mut Session) -> Result<Stream<'_>, String> {
    session
        .stream(&RunOptions::default(), &StreamOptions::default())
        .map_err(|e| e.to_string())
}

fn notify_status(env: &mut JNIEnv, obj: &JObject, msg: &str) {
    if let Ok(jmsg) = env.new_string(msg) {
        let _ = env.call_method(
            obj,
            "onStatusUpdate",
            "(Ljava/lang/String;)V",
            &[(&jmsg).into()],
        );
    }
}

/// Ensures the model is loaded. Safe to call from multiple threads concurrently.
///
/// - If already loaded, returns immediately.
/// - If another thread is loading, waits for it to finish.
/// - If no one is loading, this thread loads the model.
/// - If a previous load failed, retries.
///
/// `context` is an Android `Context`, used for asset extraction. If
/// `report_status` is true, progress goes to its `onStatusUpdate(String)`.
pub fn ensure_loaded(env: &mut JNIEnv, context: &JObject, report_status: bool) -> Result<(), String> {
    let status = |env: &mut JNIEnv, msg: &str| {
        if report_status {
            notify_status(env, context, msg);
        }
    };

    let (lock, cvar) = &*LOAD_STATE;
    let mut state = lock.lock().unwrap();

    if get_model().is_some() {
        drop(state);
        status(env, "Ready");
        return Ok(());
    }

    match &*state {
        LoadState::Loading => {
            status(env, "Waiting for model...");
            while *state == LoadState::Loading {
                state = cvar.wait(state).unwrap();
            }
            drop(state);

            if get_model().is_some() {
                status(env, "Ready");
                Ok(())
            } else {
                let msg = "Model failed to load".to_string();
                status(env, &format!("Error: {}", msg));
                Err(msg)
            }
        }
        LoadState::Idle | LoadState::Done | LoadState::Failed(_) => {
            *state = LoadState::Loading;
            drop(state);

            status(env, "Loading model...");
            let result = do_load(env, context);
            match &result {
                Ok(()) => status(env, "Ready"),
                Err(msg) => status(env, &format!("Error: {}", msg)),
            }

            let mut state = lock.lock().unwrap();
            *state = match &result {
                Ok(()) => LoadState::Done,
                Err(msg) => LoadState::Failed(msg.clone()),
            };
            cvar.notify_all();
            result
        }
    }
}

/// Loads the model on a new background thread, reporting status to `target`.
pub fn preload(jvm: Arc<jni::JavaVM>, target_ref: GlobalRef) {
    std::thread::spawn(move || {
        if let Ok(mut env) = jvm.attach_current_thread() {
            let _ = ensure_loaded(&mut env, target_ref.as_obj(), true);
        }
    });
}

/// Actually perform the model load. If loading fails due to corrupt files,
/// removes the extraction marker so the next attempt will re-extract.
fn do_load(env: &mut JNIEnv, context: &JObject) -> Result<(), String> {
    let path = assets::extract_assets(env, context).map_err(|e| format!("Asset error: {}", e))?;

    match Model::load(&path) {
        Ok(model) => {
            *GLOBAL_MODEL.lock().unwrap() = Some(model);
            Ok(())
        }
        Err(e) => {
            // Model load failed — likely a corrupt or incomplete file.
            // Remove the completion marker so the next attempt re-extracts.
            assets::invalidate_extraction();
            Err(format!("Model error: {}", e))
        }
    }
}
