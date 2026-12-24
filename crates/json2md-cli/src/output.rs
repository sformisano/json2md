use std::{
    fs, io,
    io::Write,
    path::{Path, is_separator},
};

use tempfile::NamedTempFile;

use crate::error::Error;

pub(crate) fn write_file(path: &Path, markdown: &[u8], inputs: &[&Path]) -> Result<(), Error> {
    require_file_name(path)?;
    reject_input_alias(path, inputs)?;

    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let output_error = |operation, source| Error::FileOutput {
        operation,
        path: path.to_owned(),
        source,
    };
    let mut staged = NamedTempFile::new_in(parent)
        .map_err(|source| output_error("stage Markdown output at", source))?;
    staged
        .write_all(markdown)
        .map_err(|source| output_error("write Markdown output to", source))?;
    staged
        .flush()
        .map_err(|source| output_error("flush Markdown output for", source))?;
    staged
        .persist(path)
        .map_err(|error| output_error("replace Markdown output at", error.error))?;
    Ok(())
}

/// Rejects paths that can only name a directory, such as `/`, `..`, `out/` and `out/.`.
fn require_file_name(path: &Path) -> Result<(), Error> {
    let separates = |byte: u8| is_separator(char::from(byte));
    // `Path::file_name` ignores a trailing separator and a trailing `.` component.
    let ends_as_directory = match path.as_os_str().as_encoded_bytes() {
        [.., last] if separates(*last) => true,
        [.., previous, b'.'] => separates(*previous),
        _ => false,
    };

    if path.file_name().is_none() || ends_as_directory {
        return Err(Error::OutputFileName {
            path: path.to_owned(),
        });
    }
    Ok(())
}

fn reject_input_alias(output: &Path, inputs: &[&Path]) -> Result<(), Error> {
    let destination = match file_identity(output) {
        Ok(identity) => identity,
        Err(source) if has_no_existing_target(output, &source) => return Ok(()),
        Err(source) => {
            return Err(Error::FileOutput {
                operation: "resolve output path",
                path: output.to_owned(),
                source,
            });
        }
    };

    for input in inputs {
        let supplied = file_identity(input).map_err(|source| Error::FileOutput {
            operation: "resolve supplied file",
            path: input.to_path_buf(),
            source,
        })?;
        if destination == supplied {
            return Err(Error::OutputAlias {
                output: output.to_owned(),
                input: input.to_path_buf(),
            });
        }
    }
    Ok(())
}

/// Whether a failed lookup proves that replacing `output` cannot replace a supplied file.
///
/// Other failures, such as denied access, leave open that `output` leads to a supplied file.
fn has_no_existing_target(output: &Path, error: &io::Error) -> bool {
    match error.kind() {
        io::ErrorKind::NotFound => true,
        // The same errors describe an unusable parent path, where the final entry is unknown.
        kind if kind == io::ErrorKind::NotADirectory || is_symlink_loop(error) => {
            fs::symlink_metadata(output).is_ok_and(|metadata| metadata.is_symlink())
        }
        _ => false,
    }
}

/// Identifies the file that `path` leads to, without requiring access to its contents.
#[cfg(any(unix, windows))]
fn file_identity(path: &Path) -> io::Result<file_id::FileId> {
    file_id::get_file_id(path)
}

/// Identifies the file by its resolved path, which cannot detect hard links.
#[cfg(not(any(unix, windows)))]
fn file_identity(path: &Path) -> io::Result<std::path::PathBuf> {
    fs::canonicalize(path)
}

/// `io::ErrorKind` has no stable variant for symlink loops.
fn is_symlink_loop(error: &io::Error) -> bool {
    #[cfg(unix)]
    const SYMLINK_LOOP: Option<i32> = Some(libc::ELOOP);
    #[cfg(windows)]
    const SYMLINK_LOOP: Option<i32> = {
        const ERROR_CANT_RESOLVE_FILENAME: i32 = 1921;
        Some(ERROR_CANT_RESOLVE_FILENAME)
    };
    #[cfg(not(any(unix, windows)))]
    const SYMLINK_LOOP: Option<i32> = None;

    SYMLINK_LOOP.is_some() && error.raw_os_error() == SYMLINK_LOOP
}
