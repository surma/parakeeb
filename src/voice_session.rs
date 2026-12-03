use std::sync::{
    mpsc::{self, Receiver, Sender},
    Arc, Mutex,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use jni::objects::{GlobalRef, JObject};
use jni::JNIEnv;

use crate::engine;
use crate::streaming::CommittedText;

pub struct SendStream(#[allow(dead_code)] pub cpal::Stream);
unsafe impl Send for SendStream {}
unsafe impl Sync for SendStream {}

#[derive(Clone, Copy, Debug)]
pub struct VoiceSessionConfig {
    /// Report text while the user speaks, through `onTranscriptionDelta`.
    pub stream_deltas: bool,
}

impl VoiceSessionConfig {
    pub fn ime_default() -> Self {
        Self {
            stream_deltas: true,
        }
    }

    pub fn recognize_default() -> Self {
        Self {
            stream_deltas: false,
        }
    }
}

/// Messages from the recording controls and the microphone to the worker.
enum Command {
    Start,
    Audio(Vec<f32>),
    Stop,
    Cancel,
}

pub struct VoiceSessionState {
    stream: Option<SendStream>,
    commands: Sender<Command>,
    jvm: Arc<jni::JavaVM>,
    target_ref: GlobalRef,
    last_level_sent: Arc<Mutex<std::time::Instant>>,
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

fn notify_level(env: &mut JNIEnv, obj: &JObject, level: f32) {
    let _ = env.call_method(obj, "onAudioLevel", "(F)V", &[level.into()]);
}

fn notify_string(env: &mut JNIEnv, obj: &JObject, method: &str, text: &str) {
    if let Ok(jtxt) = env.new_string(text) {
        let _ = env.call_method(obj, method, "(Ljava/lang/String;)V", &[(&jtxt).into()]);
    }
}

/// Runs on its own thread. Transcribes one recording at a time: audio is fed
/// into a stream while the user speaks, and the stream is finalized on stop.
fn run_worker(
    jvm: Arc<jni::JavaVM>,
    target_ref: GlobalRef,
    config: VoiceSessionConfig,
    commands: Receiver<Command>,
) {
    let mut env = match jvm.attach_current_thread() {
        Ok(e) => e,
        Err(e) => {
            log::error!("Voice worker failed to attach: {}", e);
            return;
        }
    };
    let obj = target_ref.as_obj();
    let mut session = None;

    let mut start_pending = false;
    loop {
        // Audio, Stop and Cancel outside a recording belong to a recording
        // that already ended; ignore them.
        while !start_pending {
            match commands.recv() {
                Ok(Command::Start) => start_pending = true,
                Ok(_) => {}
                Err(_) => return,
            }
        }
        start_pending = false;

        if session.is_none() {
            if engine::ensure_loaded(&mut env, obj, true).is_err() {
                skip_recording(&commands);
                continue;
            }
            match engine::new_session() {
                Ok(s) => session = Some(s),
                Err(e) => {
                    notify_status(&mut env, obj, &format!("Error: {}", e));
                    skip_recording(&commands);
                    continue;
                }
            }
        }

        start_pending =
            transcribe_recording(&mut env, obj, config, &commands, session.as_mut().unwrap());
    }
}

/// Discards the rest of the current recording.
fn skip_recording(commands: &Receiver<Command>) {
    while let Ok(command) = commands.recv() {
        if matches!(command, Command::Stop | Command::Cancel) {
            return;
        }
    }
}

/// Transcribes one recording. Returns true if a new recording started before
/// this one ended.
fn transcribe_recording(
    env: &mut JNIEnv,
    obj: &JObject,
    config: VoiceSessionConfig,
    commands: &Receiver<Command>,
    session: &mut transcribe_cpp::Session,
) -> bool {
    let fail = |env: &mut JNIEnv, e: String, recording_ended: bool| {
        notify_status(env, obj, &format!("Error: {}", e));
        if !recording_ended {
            skip_recording(commands);
        }
        false
    };

    let mut stream = match engine::begin_stream(session) {
        Ok(s) => s,
        Err(e) => return fail(env, e, false),
    };
    let mut text = CommittedText::default();
    let mut samples_fed = 0usize;

    loop {
        let command = match commands.recv() {
            Ok(c) => c,
            // The session was torn down.
            Err(_) => return false,
        };
        match command {
            Command::Audio(pcm) => {
                samples_fed += pcm.len();
                let update = match stream.feed(&pcm) {
                    Ok(u) => u,
                    Err(e) => return fail(env, e.to_string(), false),
                };
                if update.committed_changed {
                    let delta = text.update(&stream.text().committed);
                    if config.stream_deltas && !delta.is_empty() {
                        notify_string(env, obj, "onTranscriptionDelta", delta);
                    }
                }
            }
            Command::Stop => {
                if samples_fed == 0 {
                    notify_status(env, obj, "Error: no audio recorded. Check microphone permissions.");
                    return false;
                }
                if let Err(e) = stream.finalize() {
                    return fail(env, e.to_string(), true);
                }
                let delta = text.update(&stream.text().committed);
                if config.stream_deltas && !delta.is_empty() {
                    notify_string(env, obj, "onTranscriptionDelta", delta);
                }
                notify_string(env, obj, "onTextTranscribed", text.as_str());
                notify_status(env, obj, "Ready");
                return false;
            }
            Command::Cancel => return false,
            // A new recording began before this one stopped: drop this one
            // and transcribe the new one.
            Command::Start => return true,
        }
    }
}

pub fn init_session(env: JNIEnv, target: JObject, config: VoiceSessionConfig) -> VoiceSessionState {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );

    let vm = env.get_java_vm().expect("Failed to get JavaVM");
    let vm_arc = Arc::new(vm);
    let target_ref = env.new_global_ref(&target).expect("Failed to ref target");

    let (commands, commands_rx) = mpsc::channel();

    engine::preload(vm_arc.clone(), target_ref.clone());

    let jvm = vm_arc.clone();
    let worker_target = target_ref.clone();
    std::thread::spawn(move || run_worker(jvm, worker_target, config, commands_rx));

    VoiceSessionState {
        stream: None,
        commands,
        jvm: vm_arc,
        target_ref,
        last_level_sent: Arc::new(Mutex::new(std::time::Instant::now())),
    }
}

pub fn start_recording(mut env: JNIEnv, state: &mut VoiceSessionState) {
    let host = cpal::default_host();
    let device = match host.default_input_device() {
        Some(d) => d,
        None => {
            notify_status(
                &mut env,
                state.target_ref.as_obj(),
                "Error: no microphone available. Check permissions.",
            );
            return;
        }
    };

    let config = cpal::StreamConfig {
        channels: 1,
        sample_rate: cpal::SampleRate(16000),
        buffer_size: cpal::BufferSize::Default,
    };

    let _ = state.commands.send(Command::Start);
    let audio_tx = state.commands.clone();

    let jvm = state.jvm.clone();
    let target_ref = state.target_ref.clone();
    let last_sent = state.last_level_sent.clone();

    let stream = device.build_input_stream(
        &config,
        move |data: &[f32], _: &_| {
            let _ = audio_tx.send(Command::Audio(data.to_vec()));

            // compute RMS
            let mut sum = 0.0f32;
            for &x in data {
                sum += x * x;
            }
            let rms = (sum / (data.len() as f32)).sqrt();
            let level = (rms * 6.0).clamp(0.0, 1.0);

            // throttle updates
            let mut last = last_sent.lock().unwrap();
            if last.elapsed() >= std::time::Duration::from_millis(50) {
                *last = std::time::Instant::now();

                if let Ok(mut env) = jvm.attach_current_thread() {
                    let obj = target_ref.as_obj();
                    notify_level(&mut env, obj, level);
                }
            }
        },
        |e| log::error!("Stream err: {}", e),
        None,
    );

    match stream {
        Ok(s) => {
            s.play().ok();
            state.stream = Some(SendStream(s));
            notify_status(&mut env, state.target_ref.as_obj(), "Listening...");
        }
        Err(e) => {
            let _ = state.commands.send(Command::Cancel);
            notify_status(
                &mut env,
                state.target_ref.as_obj(),
                &format!("Error: failed to open microphone: {}", e),
            );
        }
    }
}

pub fn stop_recording(mut env: JNIEnv, state: &mut VoiceSessionState) {
    // Drop the stream to stop recording. Its callback holds the last audio
    // sender, so all audio is queued before the Stop command.
    state.stream = None;
    let _ = state.commands.send(Command::Stop);
    notify_status(&mut env, state.target_ref.as_obj(), "Transcribing...");
}

pub fn cancel_recording(mut env: JNIEnv, state: &mut VoiceSessionState) {
    state.stream = None;
    let _ = state.commands.send(Command::Cancel);
    notify_status(&mut env, state.target_ref.as_obj(), "Canceled");
}
