use miette::Diagnostic;
use thiserror::Error;

#[derive(Error, Debug, Diagnostic)]
#[allow(dead_code)]
pub enum FrusherError {

    #[error("Failed to run shell engine command: {0}")]
    #[diagnostic(code(frusher::shell::execution_failed))]
    ShellExecutionFailed(String),

    #[error("Failed to parse command output: {0}")]
    #[diagnostic(code(frusher::parser::parse_failed))]
    ParseFailed(String),

    #[error("Thread channel communication error: {0}")]
    #[diagnostic(code(frusher::concurrency::channel_error))]
    ChannelError(String),

    #[error("IO error: {0}")]
    #[diagnostic(code(frusher::io_error))]
    IoError(#[from] std::io::Error),
}
