//! `dysterm --edit`: Vim, in the console's own colours.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

const SCHEME: &str = include_str!("../assets/vim/colors/dystopia.vim");

/// The command that opens `files`. `preferred` is the editor from the config.
pub fn command(preferred: &[String], files: &[String]) -> Result<Vec<String>, String> {
    let editor = if preferred.is_empty() {
        let found = ["nvim", "vim"].into_iter().find(|e| on_path(e));
        vec![found.ok_or("neither nvim nor vim is installed")?.to_string()]
    } else {
        preferred.to_vec()
    };
    let name = Path::new(&editor[0]).file_name().and_then(OsStr::to_str).unwrap_or_default();
    if !matches!(name, "vim" | "nvim" | "vi" | "view" | "gvim") {
        // Some other editor: it would not understand Vim's arguments.
        return Ok(editor.into_iter().chain(files.iter().cloned()).collect());
    }
    let runtime = install().map_err(|e| format!("could not write the Vim colours: {e}"))?;
    Ok(vim(editor, &runtime, files))
}

fn vim(mut argv: Vec<String>, runtime: &Path, files: &[String]) -> Vec<String> {
    // After the user's vimrc, so their settings stand and only colour changes.
    // The path goes through an option value, where these characters are special.
    let mut path = String::new();
    for c in runtime.to_string_lossy().chars() {
        if matches!(c, ' ' | ',' | '\\' | '|' | '"') {
            path.push('\\');
        }
        path.push(c);
    }
    argv.push("-c".into());
    argv.push(format!("set termguicolors runtimepath^={path}"));
    argv.push("-c".into());
    argv.push("colorscheme dystopia".into());
    argv.push("--".into());
    argv.extend(files.iter().cloned());
    argv
}

/// Put the colour scheme where Vim can read it.
fn install() -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".cache")))
        .ok_or_else(|| io::Error::other("HOME is not set"))?;
    let runtime = base.join("dysterm/vim");
    let file = runtime.join("colors/dystopia.vim");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(SCHEME) {
        std::fs::create_dir_all(runtime.join("colors"))?;
        std::fs::write(&file, SCHEME)?;
    }
    Ok(runtime)
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_cannot_be_read_as_options() {
        let argv = vim(vec!["vim".into()], Path::new("/tmp/a b,c"), &["-c".into(), "notes.txt".into()]);
        assert_eq!(argv[2], r"set termguicolors runtimepath^=/tmp/a\ b\,c");
        assert_eq!(argv[argv.len() - 3..], ["--", "-c", "notes.txt"]);
    }

    #[test]
    fn another_editor_gets_only_its_files() {
        let argv = command(&["nano".into(), "-l".into()], &["x".into()]).unwrap();
        assert_eq!(argv, ["nano", "-l", "x"]);
    }
}
