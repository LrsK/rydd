use std::cmp::Reverse;
use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

struct CleaningOptions {
    replacers: Vec<(String, String)>,
    trim_whitespace: bool,
    dry_run: bool,
    //lowercase_ext: bool,
    //transliterate: bool,
}

impl Default for CleaningOptions {
    fn default() -> Self {
        CleaningOptions {
            replacers: vec![(String::from(" "), String::from("."))],
            trim_whitespace: true,
            dry_run: true,
            //lowercase_ext: false,
            //transliterate: false,
        }
    }
}

fn print_usage_and_exit() -> ! {
    println!("Usage: rydd <file or directory you want to clean>");
    std::process::exit(1);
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
        return None
    }
    
    Some(PathBuf::from(clean_str))
}

fn get_cleaning_options(os_args: env::ArgsOs) -> CleaningOptions {
    let mut opts = CleaningOptions::default();

    let mut args = os_args.skip(1);

    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-r") | Some("--replace") => {
                // next is replacer pair
                let Some(replacer_pair) = args.next() else {
                    eprintln!("invalid argument value for replace");
                    std::process::exit(1);
                };

                match replacer_pair.to_str() {
                    Some(value) => {
                        let mut parts = value.split("/");
                        let Some(from) = parts.next() else {
                            eprintln!("invalid argument value for replace");
                            std::process::exit(1);
                        };
                        let Some(to) = parts.next() else {
                            eprintln!("invalid argument value for replace");
                            std::process::exit(1);
                        };
                        opts.replacers.push((from.to_string(), to.to_string()));
                    }
                    None => {
                        eprintln!("invalid argument value for replace");
                        std::process::exit(1);
                    }
                };
            }
            Some("-x") | Some("--execute") => {
                // turn off dry run
                opts.dry_run = false;
            }
            None => continue,
            Some(&_) => continue,
        }
    }

    opts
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
    let Some(clean_path_end) = clean_name(path_str_ending, opts) else {return};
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

fn find_all_files(path: &PathBuf, _opts: &CleaningOptions) -> Result<Vec<PathBuf>, std::io::Error> {
    let mut files: Vec<PathBuf> = Vec::new();

    let starting_metadata = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("can't read {:?}: {}", path, e);
            std::process::exit(1);
        }
    };

    if starting_metadata.is_file() {
        files.push(path.clone());
        return Ok(files);
    }

    if starting_metadata.is_dir() {
        files.push(path.clone());
        // find all files in all dirs
        for entry in fs::read_dir(path)? {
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

fn main() -> io::Result<()> {
    let opts = get_cleaning_options(env::args_os());

    let Some(os_path_str) = env::args_os().last() else {
        print_usage_and_exit();
    };

    // Get a usable string
    let Some(path_str) = os_path_str.to_str() else {
        eprintln!("target contains unprocessable name");
        std::process::exit(1);
    };

    let path_buf = PathBuf::from(path_str);

    let mut files = find_all_files(&path_buf, &opts)?;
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
