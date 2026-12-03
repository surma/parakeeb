use jni::objects::JObject;
use jni::JNIEnv;
use once_cell::sync::OnceCell;
use std::io::Write;
use std::path::PathBuf;

/// The model file, stored at the root of the `model_assets` asset pack.
pub const MODEL_FILE: &str = "parakeet-unified-en-0.6b-Q4_K_M.gguf";

/// Directory that earlier versions extracted the ONNX model into.
const LEGACY_MODEL_DIR: &str = "parakeet-tdt-0.6b-v3-int8";

static EXTRACTED_PATH: OnceCell<PathBuf> = OnceCell::new();

/// Copies the model out of the APK into the app's files directory, once, and
/// returns its path. The copy goes to a temporary name first and is renamed
/// when complete, so a file at the final path is always a complete copy.
pub fn extract_assets(env: &mut JNIEnv, context: &JObject) -> anyhow::Result<PathBuf> {
    let files_dir = files_dir(env, context)?;

    let legacy = files_dir.join(LEGACY_MODEL_DIR);
    if legacy.exists() {
        log::info!("Removing legacy ONNX model directory");
        let _ = std::fs::remove_dir_all(&legacy);
    }

    let model_path = files_dir.join(MODEL_FILE);
    let _ = EXTRACTED_PATH.set(model_path.clone());
    if model_path.exists() {
        return Ok(model_path);
    }

    let partial_path = files_dir.join(format!("{}.partial", MODEL_FILE));
    copy_asset(env, context, MODEL_FILE, &partial_path)?;
    std::fs::rename(&partial_path, &model_path)?;
    log::info!("Extracted {:?}", model_path);
    Ok(model_path)
}

/// Deletes the extracted model so that the next load extracts it again.
pub fn invalidate_extraction() {
    if let Some(path) = EXTRACTED_PATH.get() {
        log::warn!("Model load failed, removing {:?} for re-extraction", path);
        let _ = std::fs::remove_file(path);
    }
}

fn files_dir(env: &mut JNIEnv, context: &JObject) -> anyhow::Result<PathBuf> {
    let files_dir_obj = env
        .call_method(context, "getFilesDir", "()Ljava/io/File;", &[])?
        .l()?;
    let path_str_obj = env
        .call_method(&files_dir_obj, "getAbsolutePath", "()Ljava/lang/String;", &[])?
        .l()?;
    let path: String = env.get_string(&path_str_obj.into())?.into();
    Ok(PathBuf::from(path))
}

fn copy_asset(
    env: &mut JNIEnv,
    context: &JObject,
    asset_path: &str,
    target: &PathBuf,
) -> anyhow::Result<()> {
    const BUFFER_SIZE: usize = 1 << 20;

    let asset_manager = env
        .call_method(context, "getAssets", "()Landroid/content/res/AssetManager;", &[])?
        .l()?;
    let path_jstring = env.new_string(asset_path)?;
    let stream = env
        .call_method(
            &asset_manager,
            "open",
            "(Ljava/lang/String;)Ljava/io/InputStream;",
            &[(&path_jstring).into()],
        )?
        .l()?;

    let mut file = std::fs::File::create(target)?;
    let buffer_j = env.new_byte_array(BUFFER_SIZE as i32)?;
    let mut buffer = vec![0i8; BUFFER_SIZE];
    loop {
        let n = env
            .call_method(&stream, "read", "([B)I", &[(&buffer_j).into()])?
            .i()?;
        if n < 0 {
            break;
        }
        let n = n as usize;
        env.get_byte_array_region(&buffer_j, 0, &mut buffer[..n])?;
        let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr() as *const u8, n) };
        file.write_all(bytes)?;
    }
    env.call_method(&stream, "close", "()V", &[])?;
    file.sync_all()?;
    Ok(())
}
