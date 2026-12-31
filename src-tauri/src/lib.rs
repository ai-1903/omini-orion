//! Thin Tauri adapter: every command here delegates to `orion-core`.

use std::path::PathBuf;

use orion_core::checksum::ChecksumResult;
use orion_core::textconf::DocFormat;
use orion_core::transfer::TransferInfo;
use orion_core::unzip::UnzipOutcome;
use orion_core::{OrionError, Result, checksum, pack, qrcode, textconf, transfer, unzip};

/// Run a blocking core-engine task off the UI thread.
async fn run_blocking<F, T>(task: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|err| OrionError::Other(format!("background task failed: {err}")))?
}

#[tauri::command]
async fn pack_paths(paths: Vec<String>, output: String) -> Result<String> {
    run_blocking(move || {
        let inputs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let out = pack::pack(&inputs, &PathBuf::from(output))?;
        Ok(out.display().to_string())
    })
    .await
}

#[tauri::command]
async fn batch_unzip(
    dir: String,
    template: String,
    start: u32,
    end: u32,
    out_root: Option<String>,
) -> Result<Vec<UnzipOutcome>> {
    run_blocking(move || {
        unzip::batch_unzip(
            &PathBuf::from(dir),
            &template,
            start,
            end,
            out_root.map(PathBuf::from).as_deref(),
        )
    })
    .await
}

#[tauri::command]
async fn file_checksum(path: String) -> Result<ChecksumResult> {
    run_blocking(move || checksum::compute_file(&PathBuf::from(path))).await
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String> {
    std::fs::read_to_string(path).map_err(Into::into)
}

#[tauri::command]
fn write_text_file(path: String, content: String) -> Result<()> {
    std::fs::write(path, content)?;
    Ok(())
}

#[tauri::command]
fn textconf_format(format: String, content: String) -> Result<String> {
    textconf::format(DocFormat::from_name(&format)?, &content)
}

#[tauri::command]
fn textconf_validate(format: String, content: String) -> Result<String> {
    textconf::validate(DocFormat::from_name(&format)?, &content)
}

#[tauri::command]
fn textconf_convert(from: String, to: String, content: String) -> Result<String> {
    textconf::convert(
        DocFormat::from_name(&from)?,
        DocFormat::from_name(&to)?,
        &content,
    )
}

#[tauri::command]
fn qrcode_svg(text: String, size: Option<u32>) -> Result<String> {
    qrcode::generate_svg(&text, size)
}

#[tauri::command]
fn transfer_start(directory: String, port: Option<u16>) -> Result<TransferInfo> {
    transfer::start(&PathBuf::from(directory), port)
}

#[tauri::command]
fn transfer_status() -> Option<TransferInfo> {
    transfer::status()
}

#[tauri::command]
fn transfer_stop() {
    transfer::stop()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            pack_paths,
            batch_unzip,
            file_checksum,
            read_text_file,
            write_text_file,
            textconf_format,
            textconf_validate,
            textconf_convert,
            qrcode_svg,
            transfer_start,
            transfer_status,
            transfer_stop
        ])
        .run(tauri::generate_context!())
        .expect("error while running Omini ORION");
}
