use std::{collections::BTreeSet, ffi::OsString, fs, path::Path};

use super::support::{Assets, assert_contains, assert_failure, assert_success, fixture_path, read};

fn entries(directory: &Path) -> BTreeSet<OsString> {
    fs::read_dir(directory)
        .expect("list the case directory")
        .map(|entry| entry.expect("read a directory entry").file_name())
        .collect()
}

#[test]
fn bare_relative_output_is_written_to_the_working_directory() {
    let assets = Assets::new();
    let before = assets.snapshot();
    let expected = read(&fixture_path("document.md"));

    // The second run replaces the file that the first one created.
    for _ in 0..2 {
        let output = assets.render_from_directory(Path::new("output.md"));

        assert_success(&output, b"");
        assert_eq!(read(&assets.path("output.md")), expected);
        assets.assert_unchanged(&before);
    }
}

#[test]
fn output_paths_without_a_file_name_are_rejected_before_staging() {
    let assets = Assets::new();
    let before = assets.snapshot();
    fs::create_dir(assets.path("directory")).expect("prepare a directory");
    fs::write(assets.path("existing.md"), b"existing").expect("prepare existing Markdown");
    let original_entries = entries(assets.directory());

    let mut paths = vec![
        "/",
        ".",
        "..",
        "directory/..",
        "directory/",
        "directory/.",
        "existing.md/",
        "missing/",
        "missing/.",
    ];
    if cfg!(windows) {
        paths.extend([r"C:\", "C:", r"directory\", r"directory\."]);
    }

    for path in paths {
        let stderr = assert_failure(&assets.render_from_directory(Path::new(path)));

        // Staging failures use a different diagnostic, even when they leave no file behind.
        assert_contains(
            &stderr,
            &format!("output path '{path}' must end in a file name"),
        );
        assert_eq!(entries(assets.directory()), original_entries, "{path}");
        assert_eq!(read(&assets.path("existing.md")), b"existing");
        assets.assert_unchanged(&before);
    }
}

#[cfg(unix)]
mod unix {
    use std::{
        fs::Permissions,
        io::ErrorKind,
        os::unix::fs::{PermissionsExt, symlink},
        path::PathBuf,
    };

    use super::*;

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, Permissions::from_mode(mode)).expect("set fixture permissions");
    }

    #[test]
    fn final_symlinks_with_unresolvable_targets_are_replaced() {
        let expected = read(&fixture_path("document.md"));

        for target in [
            "missing.md",
            "missing-directory/missing.md",
            "output.md",
            "loop.md",
            "input.json/child",
        ] {
            let assets = Assets::new();
            let before = assets.snapshot();
            let destination = assets.path("output.md");
            let other = assets.path("loop.md");
            symlink("output.md", &other).expect("create the other half of a symlink loop");
            symlink(target, &destination).expect("create a broken output symlink");

            assert_success(&assets.render(Some(&destination)), b"");

            assert!(!destination.is_symlink(), "{target}");
            assert_eq!(read(&destination), expected, "{target}");
            assert_eq!(
                fs::read_link(&other).expect("the other symlink is unchanged"),
                PathBuf::from("output.md")
            );
            assert!(!assets.path("missing.md").exists());
            assert!(!assets.path("missing-directory").exists());
            assets.assert_unchanged(&before);
        }
    }

    #[test]
    fn symlinks_to_unrelated_files_are_replaced_without_changing_the_target() {
        let assets = Assets::new();
        let before = assets.snapshot();
        let target = assets.path("unrelated.md");
        fs::write(&target, b"unrelated").expect("prepare an unrelated file");
        let destination = assets.path("output.md");
        symlink(&target, &destination).expect("create an output symlink");

        assert_success(&assets.render(Some(&destination)), b"");

        assert!(!destination.is_symlink());
        assert_eq!(read(&destination), read(&fixture_path("document.md")));
        assert_eq!(read(&target), b"unrelated");
        assets.assert_unchanged(&before);
    }

    #[test]
    fn unresolvable_intermediate_path_components_are_errors() {
        let assets = Assets::new();
        let before = assets.snapshot();
        symlink("loop", assets.path("loop")).expect("create a symlink loop");
        symlink("missing", assets.path("dangling")).expect("create a dangling symlink");
        let original_entries = entries(assets.directory());

        for path in [
            "input.json/output.md",
            "loop/output.md",
            "dangling/output.md",
        ] {
            let destination = assets.path(path);
            let stderr = assert_failure(&assets.render(Some(&destination)));

            assert_contains(&stderr, &destination.display().to_string());
            assert_contains(&stderr, "os error");
            assert_eq!(entries(assets.directory()), original_entries, "{path}");
            assert!(assets.path("loop").is_symlink());
            assert!(assets.path("dangling").is_symlink());
            assets.assert_unchanged(&before);
        }
    }

    #[test]
    fn unreadable_existing_output_is_replaced() {
        let expected = read(&fixture_path("document.md"));

        for mode in [0o000, 0o200] {
            let assets = Assets::new();
            let before = assets.snapshot();
            let destination = assets.path("output.md");
            fs::write(&destination, b"existing").expect("prepare existing Markdown");
            set_mode(&destination, mode);

            assert_success(&assets.render(Some(&destination)), b"");

            assert_eq!(read(&destination), expected, "{mode:o}");
            assets.assert_unchanged(&before);
        }
    }

    #[test]
    fn symlinks_with_inaccessible_targets_are_errors() {
        let assets = Assets::new();
        let before = assets.snapshot();
        let directory = assets.path("inaccessible");
        fs::create_dir(&directory).expect("prepare a directory");
        let target = directory.join("target.md");
        fs::write(&target, b"target").expect("prepare the target");
        let destination = assets.path("output.md");
        symlink(&target, &destination).expect("create an output symlink");

        set_mode(&directory, 0o000);
        let access = fs::metadata(&target).map_err(|error| error.kind());
        let output = assets.render(Some(&destination));
        set_mode(&directory, 0o700);

        if access.is_ok() {
            eprintln!("not exercised: this user bypasses directory permissions");
            return;
        }
        assert_eq!(access.err(), Some(ErrorKind::PermissionDenied));
        let stderr = assert_failure(&output);
        assert_contains(&stderr, "resolve output path");
        assert_contains(&stderr, "os error");
        assert_eq!(
            fs::read_link(&destination).expect("the output is still a symlink"),
            target
        );
        assert_eq!(read(&target), b"target");
        assets.assert_unchanged(&before);
    }
}
