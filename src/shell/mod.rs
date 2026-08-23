pub mod credentials;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrivilegeMode {
    DirectRoot,
    PasswordlessSudo,
    PasswordSudo(String),
    None,
}


use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use crate::error::FrusherError;

/// Locates the brush executable on the system.
fn find_brush_path() -> String {
    // Check common locations, default to system PATH lookup
    let paths = [
        "/home/gnu/.cargo/bin/brush",
        "/usr/local/bin/brush",
        "/usr/bin/brush",
    ];
    for path in &paths {
        if std::path::Path::new(path).exists() {
            return path.to_string();
        }
    }
    "brush".to_string()
}

/// Executes a shell script in the brush shell engine.
pub async fn execute_in_brush(
    script: &str,
    stdin_data: Option<&str>,
) -> Result<String, FrusherError> {
    let brush_path = find_brush_path();
    let mut child = Command::new(&brush_path)
        .arg("-c")
        .arg(script)
        .stdin(if stdin_data.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| FrusherError::ShellExecutionFailed(format!("Failed to spawn brush shell: {e}")))?;

    if let Some(data) = stdin_data {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(data.as_bytes()).await;
            let _ = stdin.write_all(b"\n").await;
            let _ = stdin.flush().await;
        }
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| FrusherError::ShellExecutionFailed(format!("Failed to wait for brush shell: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(FrusherError::ShellExecutionFailed(format!(
            "Brush process exited with non-zero code ({}): {}",
            output.status.code().unwrap_or(-1),
            stderr
        )));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

use tokio::io::{AsyncBufReadExt, BufReader};

/// Executes a shell script in the brush shell engine and streams output.
/// Returns Ok(true) if the output indicates "kept back" packages.
pub async fn execute_and_stream_in_brush(
    script: &str,
    stdin_data: Option<&str>,
    prefix: &str,
    verbose: bool,
) -> Result<bool, FrusherError> {
    let brush_path = find_brush_path();
    let mut child = Command::new(&brush_path)
        .arg("-c")
        .arg(script)
        .stdin(if stdin_data.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| FrusherError::ShellExecutionFailed(format!("Failed to spawn brush shell: {e}")))?;

    if let Some(data) = stdin_data {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(data.as_bytes()).await;
            let _ = stdin.write_all(b"\n").await;
            let _ = stdin.flush().await;
        }
    }

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

    let mut stdout_reader = BufReader::new(stdout).lines();
    let mut stderr_reader = BufReader::new(stderr).lines();

    let mut log_buffer = Vec::new();
    let mut stdout_done = false;
    let mut stderr_done = false;
    let mut has_kept_back = false;

    loop {
        tokio::select! {
            line = stdout_reader.next_line(), if !stdout_done => {
                match line {
                    Ok(Some(l)) => {
                        if l.to_lowercase().contains("kept back") {
                            has_kept_back = true;
                        }
                        if verbose {
                            println!("[{prefix}] {l}");
                        } else {
                            log_buffer.push(format!("[{prefix}] {l}"));
                        }
                    }
                    _ => {
                        stdout_done = true;
                    }
                }
            }
            line = stderr_reader.next_line(), if !stderr_done => {
                match line {
                    Ok(Some(l)) => {
                        if verbose {
                            eprintln!("[{prefix}] [STDERR] {l}");
                        } else {
                            log_buffer.push(format!("[{prefix}] [STDERR] {l}"));
                        }
                    }
                    _ => {
                        stderr_done = true;
                    }
                }
            }
            status = child.wait() => {
                let status = status.map_err(|e| FrusherError::ShellExecutionFailed(format!("Failed to wait for brush: {e}")))?;

                // Drain remaining outputs
                while let Ok(Some(l)) = stdout_reader.next_line().await {
                    if l.to_lowercase().contains("kept back") {
                        has_kept_back = true;
                    }
                    if verbose {
                        println!("[{prefix}] {l}");
                    } else {
                        log_buffer.push(format!("[{prefix}] {l}"));
                    }
                }
                while let Ok(Some(l)) = stderr_reader.next_line().await {
                    if verbose {
                        eprintln!("[{prefix}] [STDERR] {l}");
                    } else {
                        log_buffer.push(format!("[{prefix}] [STDERR] {l}"));
                    }
                }

                if !status.success() {
                    if !verbose {
                        eprintln!("❌ [{prefix}] Upgrade task failed. Showing last buffered logs:");
                        let start = if log_buffer.len() > 15 { log_buffer.len() - 15 } else { 0 };
                        for log in &log_buffer[start..] {
                            eprintln!("  {log}");
                        }
                    }
                    return Err(FrusherError::ShellExecutionFailed(format!(
                        "Brush process exited with non-zero code ({})",
                        status.code().unwrap_or(-1)
                    )));
                }
                break;
            }
        }
    }

    Ok(has_kept_back)
}


