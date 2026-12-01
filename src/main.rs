use std::cmp::Reverse;
use std::env;
use std::error::Error;
use std::fmt::Display;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::str::FromStr;

enum Argument {
    Replace(String),
    Execute,
    LowercaseExt,
    Help,
    Path(PathBuf),
}

impl FromStr for Argument {
    type Err = ConfigErr;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "-r" | "--replace" => Ok(Argument::Replace(String::new())),
            "-x" | "--execute" => Ok(Argument::Execute),
            "-l" | "--lowercase-ext" => Ok(Argument::LowercaseExt),
            "-h" | "--help" => Ok(Argument::Help),
            _ => Ok(Argument::Path(PathBuf::from(s))),
        }
    }
}

#[derive(Debug)]
enum ConfigErr {
    InvalidArgument(String),
    InvalidArgumentMissingFrom,
}

impl Display for ConfigErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigErr::InvalidArgument(msg) => write!(f, "Invalid argument: {}", msg),
            ConfigErr::InvalidArgumentMissingFrom => write!(f, "Invalid argument missing 'from'"),
        }
    }
}

impl Error for ConfigErr {}

#[derive(Debug)]
enum FileErr {
    InvalidPath(String),
}

impl Display for FileErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileErr::InvalidPath(msg) => write!(f, "Invalid path: {}", msg),
        }
    }
}

impl Error for FileErr {}

#[derive(Debug)]
enum RyddError {
    Config(ConfigErr),
    File(FileErr),
    Io(std::io::Error),
}

impl Display for RyddError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RyddError::Config(err) => write!(f, "Config error: {}", err),
            RyddError::File(err) => write!(f, "File error: {}", err),
            RyddError::Io(err) => write!(f, "I/O error: {}", err),
        }
    }
}

impl From<ConfigErr> for RyddError {
    fn from(err: ConfigErr) -> Self {
        RyddError::Config(err)
    }
}

impl From<FileErr> for RyddError {
    fn from(err: FileErr) -> Self {
        RyddError::File(err)
    }
}

impl From<std::io::Error> for RyddError {
    fn from(err: std::io::Error) -> Self {
        RyddError::Io(err)
    }
}

struct Replacer {
    from: String,
    to: String,
}

impl FromStr for Replacer {
    type Err = ConfigErr;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (from, to) = s.split_once("/").ok_or(ConfigErr::InvalidArgument(
            "replacer need a / delimiter".to_string(),
        ))?;

        if from.is_empty() {
            return Err(ConfigErr::InvalidArgumentMissingFrom);
        }

        Ok(Replacer {
            from: from.to_string(),
            to: to.to_string(),
        })
    }
}

struct CleaningOptions {
    replacers: Vec<Replacer>,
    trim_whitespace: bool,
    dry_run: bool,
    lowercase_ext: bool,
    //transliterate: bool,
}

impl Default for CleaningOptions {
    fn default() -> Self {
        CleaningOptions {
            replacers: vec![Replacer {
                from: " ".to_string(),
                to: ".".to_string(),
            }],
            trim_whitespace: true,
            dry_run: true,
            lowercase_ext: false,
            //transliterate: false,
        }
    }
}

/*
* This is a function that cleans up a file or directory name
* according to rules given to it in CleaningOptions
*
* */
fn clean_name(name: &str, opts: &CleaningOptions) -> Option<PathBuf> {
    let mut clean_str = String::from(name);
    // Trim whitespace if the option is set
    if opts.trim_whitespace {
        clean_str = clean_str.trim().to_string();
    }

    // Apply any replacement rules
    if !opts.replacers.is_empty() {
        for replacer in &opts.replacers {
            clean_str = clean_str.replace(&replacer.from, &replacer.to);
        }
    }

    // Lowercase the extension if the option is set
    if opts.lowercase_ext {
        if let Some(pos) = clean_str.rfind('.') {
            let (base, ext) = clean_str.split_at(pos);
            clean_str = format!("{}{}", base, ext.to_lowercase());
        }
    }

    // If nothing changed, return None to indicate no change needed
    if clean_str == name {
        return None;
    }

    Some(PathBuf::from(clean_str))
}

fn get_cleaning_options(args: env::Args) -> Result<(PathBuf, CleaningOptions), ConfigErr> {
    let mut opts = CleaningOptions::default();
    let mut path = None;
    let mut args = args.skip(1).peekable();

    while let Some(arg) = args.next() {
        match Argument::from_str(arg.as_str()) {
            // Get any replacement rules
            Ok(Argument::Replace(replacer_arg)) => {
                let replacer_arg = args.next().ok_or(ConfigErr::InvalidArgument(
                    "invalid value for replace".to_string(),
                ))?;
                let replacer = Replacer::from_str(&replacer_arg)?;
                opts.replacers.push(replacer);
            }
            // Execute, not dry run
            Ok(Argument::Execute) => {
                // turn off dry run
                opts.dry_run = false;
            }
            Ok(Argument::LowercaseExt) => {
                opts.lowercase_ext = true;
            }
            Ok(Argument::Help) => {
                return Err(ConfigErr::InvalidArgument(
                    "Usage: rydd <file or directory you want to clean>".to_string(),
                ));
            }
            // Get the path to start cleaning from, should be last
            Ok(Argument::Path(arg)) => {
                match fs::symlink_metadata(&arg) {
                    Ok(p) => p,
                    Err(_) => {
                        return Err(ConfigErr::InvalidArgument(
                            "invalid path provided".to_string(),
                        ));
                    }
                };
                path = Some(PathBuf::from(arg));
            }
            Err(_) => {
                return Err(ConfigErr::InvalidArgument(format!(
                    "invalid argument provided: {}",
                    arg
                )));
            }
        }
    }

    let path = path.ok_or(ConfigErr::InvalidArgument(
        "invalid path provided".to_string(),
    ))?;

    Ok((path, opts))
}

fn rename_last_path_component(path: &Path, opts: &CleaningOptions) -> Result<(), RyddError> {
    fs::symlink_metadata(path).map_err(|e| {
        FileErr::InvalidPath(format!("could not get metadata for {:?}: {}", path, e))
    })?;

    let os_path_str_ending = path.file_name().ok_or(FileErr::InvalidPath(format!(
        "could not get file name for {:?}",
        path
    )))?;

    let Some(path_str_ending) = os_path_str_ending.to_str() else {
        return Err(FileErr::InvalidPath(format!(
            "could not convert file name to string for {:?}",
            path
        ))
        .into());
    };

    // Clean the last part of the path only
    let Some(clean_path_end) = clean_name(path_str_ending, opts) else {
        return Ok(());
    };

    let new_path = path.with_file_name(&clean_path_end);

    if fs::symlink_metadata(&new_path).is_ok() {
        return Err(FileErr::InvalidPath(format!(
            "could not rename {:?} to {:?}: new name already exists",
            path, new_path
        ))
        .into());
    }

    if opts.dry_run {
        println!("DRY RUN: renamed {path:?} to {new_path:?}");
    } else {
        fs::rename(path, &new_path)?;
        println!("renamed {path:?} to {new_path:?}");
    }
    Ok(())
}

fn find_all_files(path: &PathBuf, _opts: &CleaningOptions) -> Result<Vec<PathBuf>, RyddError> {
    let mut files: Vec<PathBuf> = Vec::new();

    let starting_metadata = fs::symlink_metadata(path).map_err(|e| {
        FileErr::InvalidPath(format!("could not get metadata for {:?}: {}", path, e))
    })?;

    if starting_metadata.is_file() {
        files.push(path.clone());
        return Ok(files);
    }

    if starting_metadata.is_dir() {
        files.push(path.clone());
        // find all files in all dirs
        for entry in fs::read_dir(path).map_err(|e| {
            FileErr::InvalidPath(format!("could not read directory {:?}: {}", path, e))
        })? {
            match entry {
                Ok(entry) => {
                    let discovered_path = entry.path();
                    if discovered_path.is_file() {
                        files.push(discovered_path.clone());
                    }
                    if discovered_path.is_dir() {
                        files.extend(find_all_files(&discovered_path, _opts)?);
                    }
                }
                Err(e) => {
                    eprintln!("can't read {:?}: {}", path, e);
                    std::process::exit(1);
                }
            }
        }
    }

    Ok(files)
}

fn run() -> Result<(), RyddError> {
    let (path, opts) = get_cleaning_options(env::args())?;

    let mut files = find_all_files(&path, &opts)?;

    files.sort_by_key(|file| Reverse(file.components().count()));

    for file in files {
        rename_last_path_component(&file, &opts)?;
    }

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {}", e);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_whitespace() {
        assert_eq!(
            clean_name("  myfile.jpg    ", &CleaningOptions::default()),
            Some(PathBuf::from("myfile.jpg"))
        );
    }
}
