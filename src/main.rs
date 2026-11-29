use std::cmp::Reverse;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

struct CleaningOptions {
    starting_path: Option<PathBuf>,
    replacers: Vec<(String, String)>,
    trim_whitespace: bool,
    dry_run: bool,
    //lowercase_ext: bool,
    //transliterate: bool,
}

impl Default for CleaningOptions {
    fn default() -> Self {
        CleaningOptions {
            starting_path: None,
            replacers: vec![(String::from(" "), String::from("."))],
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
        for (from, to) in &opts.replacers {
            clean_str = clean_str.replace(from, to);
        }
    }
    if clean_str == name {
        return None;
    }

    Some(PathBuf::from(clean_str))
}

fn get_cleaning_options(args: env::Args) -> Result<CleaningOptions, String> {
    let mut opts = CleaningOptions::default();

    let mut args = args.skip(1).peekable();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            // Get any replacement rules
            "-r" | "--replace" => {
                let replacers = args.next().ok_or("invalid argument value for replace")?;

                let (from, to) = replacers
                    .split_once("/")
                    .ok_or("invalid argument value for replace")?;

                if from.is_empty() {
                    return Err("invalid argument value for replace".to_string());
                }

                opts.replacers.push((from.to_string(), to.to_string()));
            }
            // Execute, not dry run
            "-x" | "--execute" => {
                // turn off dry run
                opts.dry_run = false;
            }
            "-h" | "--help" => {
                return Err("Usage: rydd <file or directory you want to clean>".to_string());
            }
            // Get the path to start cleaning from, should be last
            _ if args.peek().is_none() => {
                match fs::symlink_metadata(&arg) {
                    Ok(p) => p,
                    Err(_) => return Err("invalid path provided".to_string()),
                };
                opts.starting_path = Some(PathBuf::from(arg));
            }
            _ => {}
        }
    }

    if opts.starting_path.is_none() {
        return Err("invalid path provided".to_string());
    }

    Ok(opts)
}

fn rename_last_path_component(path: &Path, opts: &CleaningOptions) {
    match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("can't read {:?}: {}", path, e);
            std::process::exit(1);
        }
    };

    let Some(os_path_str_ending) = path.file_name() else {
        eprintln!("invalid path {:?}", path);
        std::process::exit(1);
    };

    let Some(path_str_ending) = os_path_str_ending.to_str() else {
        eprintln!("invalid path {:?}", path);
        std::process::exit(1);
    };

    // Clean the last part of the path only
    let Some(clean_path_end) = clean_name(path_str_ending, opts) else {
        return;
    };
    let new_path = path.with_file_name(&clean_path_end);

    match fs::symlink_metadata(&new_path) {
        Ok(_) => {
            // This should not happen, the new path already exists.
            eprintln!("could not rename {path:?} to {new_path:?}: new name already exists");
            std::process::exit(1);
        }
        Err(_) => (),
    };

    if opts.dry_run {
        println!("DRY RUN: renamed {path:?} to {new_path:?}");
    } else {
        match fs::rename(path, &new_path) {
            Ok(()) => {
                println!("renamed {path:?} to {new_path:?}");
            }
            Err(e) => {
                eprintln!("could not rename '{path:?}': {e}");
                std::process::exit(1);
            }
        }
    }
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
    let opts = get_cleaning_options(env::args())?;

    let Some(starting_path) = opts.starting_path.clone() else {
        return Err("missing path".to_string());
    };

    let mut files = find_all_files(&starting_path, &opts).map_err(|e| format!("error: {}", e))?;
    files.sort_by_key(|file| Reverse(file.components().count()));
    for file in files {
        rename_last_path_component(&file, &opts);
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
