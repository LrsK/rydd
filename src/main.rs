use std::cmp::Reverse;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::str::FromStr;

use crate::RyddErr::InvalidArgumentMissingFrom;

enum Outcomes {
    Help(String),
    PrintDryRun(String),
    PrintNormal(String),
}

struct Replacer {
    from: String,
    to: String,
}

enum RyddErr {
    InvalidArgument(String),
    InvalidArgumentMissingFrom(String),
}

impl FromStr for Replacer {
    type Err = RyddErr;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (from, to) = s
            .split_once("/")
            .ok_or(RyddErr::InvalidArgument("replacer need a / delimiter".to_string()))?;

        if from.is_empty() {
            return Err(InvalidArgumentMissingFrom("invalid argument value for replace".to_string()));

        }

        Ok(Replacer{from: from.to_string(), to: to.to_string()})
    }
}

struct CleaningOptions {
    replacers: Vec<Replacer>,
    trim_whitespace: bool,
    dry_run: bool,
    //lowercase_ext: bool,
    //transliterate: bool,
}

impl Default for CleaningOptions {
    fn default() -> Self {
        CleaningOptions {
            replacers: vec![Replacer{ from: " ".to_string(), to: ".".to_string() }],
            trim_whitespace: true,
            dry_run: true,
            //lowercase_ext: false,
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
    if opts.trim_whitespace {
        clean_str = clean_str.trim().to_string();
    }
    if !opts.replacers.is_empty() {
        for replacer in &opts.replacers {
            clean_str = clean_str.replace(&replacer.from, &replacer.to);
        }
    }
    if clean_str == name {
        return None;
    }

    Some(PathBuf::from(clean_str))
}

fn get_cleaning_options(args: env::Args) -> Result<(PathBuf, CleaningOptions), RyddErr> {
    let mut opts = CleaningOptions::default();
    let mut path = None;
    let mut args = args.skip(1).peekable();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            // Get any replacement rules
            "-r" | "--replace" => {
                let replacer_arg = args.next().ok_or(RyddErr::InvalidArgument("invalid argument value for replace".to_string()))?;
                let replacer = Replacer::from_str(&replacer_arg)?;
                opts.replacers.push(replacer);
            }
            // Execute, not dry run
            "-x" | "--execute" => {
                // turn off dry run
                opts.dry_run = false;
            }
            "-h" | "--help" => {
                return RyddErr::from_str("Usage: rydd <file or directory you want to clean>".to_string());
            }
            // Get the path to start cleaning from, should be last
            _ if args.peek().is_none() => {
                match fs::symlink_metadata(&arg) {
                    Ok(p) => p,
                    Err(_) => return RyddErr("invalid path provided".to_string()),
                };
                path = Some(PathBuf::from(arg));
            }
            other => {
                return RyddErr(format!("Unexpected argument: {other:?}"));
            }
        }
    }

    let path = path.ok_or("invalid path provided")?;

    Ok((path, opts))
}

fn rename_last_path_component(path: &Path, opts: &CleaningOptions) -> Result<(), String> {
    fs::symlink_metadata(path).map_err(|e| format!("can't read {:?}: {}", path, e))?;

    let os_path_str_ending = path.file_name().ok_or(format!("invalid path {:?}", path))?;

    let path_str_ending = os_path_str_ending
        .to_str()
        .ok_or(format!("invalid path {:?}", path))?;

    // Clean the last part of the path only
    let Some(clean_path_end) = clean_name(path_str_ending, opts) else {
        return Ok(());
    };

    let new_path = path.with_file_name(&clean_path_end);

    if fs::symlink_metadata(&new_path).is_ok() {
        return Err(format!(
            "could not rename {:?} to {:?}: new name already exists",
            path, new_path
        ));
    }

    if opts.dry_run {
        println!("DRY RUN: renamed {path:?} to {new_path:?}");
    } else {
        fs::rename(path, &new_path)
            .map_err(|e| format!("could not rename {:?} to {:?}: {:?}", path, new_path, e))?;
        println!("renamed {path:?} to {new_path:?}");
    }
    Ok(())
}

fn find_all_files(path: &PathBuf, _opts: &CleaningOptions) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = Vec::new();

    let Ok(starting_metadata) = fs::symlink_metadata(path) else {
        return Err(format!("can't read given path {:?}", path));
    };

    if starting_metadata.is_file() {
        files.push(path.clone());
        return Ok(files);
    }

    if starting_metadata.is_dir() {
        files.push(path.clone());
        // find all files in all dirs
        for entry in fs::read_dir(path).map_err(|e| format!("can't read path {:?}: {}", path, e))? {
            match entry {
                Ok(entry) => {
                    let discovered_path = entry.path();
                    if discovered_path.is_file() {
                        files.push(discovered_path.clone());
                    }
                    if discovered_path.is_dir() {
                        files.extend(
                            find_all_files(&discovered_path, _opts)
                                .map_err(|e| format!("can't read path {:?}: {}", path, e))?,
                        );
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

fn main() -> Result<(), String> {
    let (path, opts) = get_cleaning_options(env::args())?;

    let mut files = find_all_files(&path, &opts).map_err(|e| format!("error: {}", e))?;
    files.sort_by_key(|file| Reverse(file.components().count()));
    for file in files {
        let _ = rename_last_path_component(&file, &opts)?;
    }

    Ok(())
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
