use std::cmp::Reverse;
use std::env;
use std::error::Error;
use std::fmt::Display;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::str::FromStr;

enum ArgParseOutcomes {
    ParsedArgs(PathBuf, CleaningOptions),
    QuitAndPrintUsage,
}

fn print_usage() {
    std::println!(
        "
Usage: rydd [options] file-or-directory-to-renaming-from

Options:

    -r  | --replace        A pattern in the files and directories you want to replace.
                           The replace argument has the form <from>/<to>. The from
                           field must be filled out. By default the program will replace
                           spaces \" \" with periods \".\".

    -x  | --execute        Put the desired changes into effect. Without this flag,
                           the result will only be printed to the screen without
                           changing anything.

    -le | --lowercase-ext  If any files or directories are found with extensions that
                           are capitalised, the extension will be lowercased.

    -nt | --no-trim        Trimming whitespace from the files and directories is default
                           behaviour, setting this flags turns that off.

    -h  | --help           Print this usage message.    


    These are not yet implemented:

    -l  | --lowercase      Lowercase all files and directories in the path.

"
    );
}

enum Argument {
    Replace(String),
    Execute,
    LowercaseExt,
    NoTrim,
    Help,
    Path(PathBuf),
}

impl Argument {
    fn parse(arg: &str, rest: &mut impl Iterator<Item = String>) -> Result<Self, ConfigErr> {
        match arg {
            "-r" | "--replace" => {
                let replacer_arg = rest.next().ok_or(ConfigErr::InvalidArgument(
                    "invalid value for replace".to_string(),
                ))?;
                Ok(Argument::Replace(replacer_arg))
            }
            "-x" | "--execute" => Ok(Argument::Execute),
            "-le" | "--lowercase-ext" => Ok(Argument::LowercaseExt),
            "-nt" | "--no-trim" => Ok(Argument::NoTrim),
            "-h" | "--help" => Ok(Argument::Help),
            arg if arg.starts_with('-') => Err(ConfigErr::InvalidArgument(format!(
                "unknown option {}",
                arg
            ))),
            _ => Ok(Argument::Path(PathBuf::from(arg))),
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
    IoError(String),
    CantRead(PathBuf, io::Error),
    InvalidPath(PathBuf),
}

impl Display for FileErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileErr::IoError(msg) => write!(f, "IO error: {}", msg),
            FileErr::CantRead(path, err) => write!(f, "Can't read {:?}: {}", path, err),
            FileErr::InvalidPath(path) => write!(f, "Invalid path: {:?}", path),
        }
    }
}

impl Error for FileErr {}

#[derive(Debug)]
enum RyddErr {
    Config(ConfigErr),
    File(FileErr),
    Io(std::io::Error),
}

impl Display for RyddErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RyddErr::Config(err) => write!(f, "Config error: {}", err),
            RyddErr::File(err) => write!(f, "File error: {}", err),
            RyddErr::Io(err) => write!(f, "I/O error: {}", err),
        }
    }
}

impl Error for RyddErr {}

impl From<ConfigErr> for RyddErr {
    fn from(err: ConfigErr) -> Self {
        RyddErr::Config(err)
    }
}

impl From<FileErr> for RyddErr {
    fn from(err: FileErr) -> Self {
        RyddErr::File(err)
    }
}

impl From<std::io::Error> for RyddErr {
    fn from(err: std::io::Error) -> Self {
        RyddErr::Io(err)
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
            "replacer needs a / delimiter".to_string(),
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

    // Lowercase the extension if the option is set
    if opts.lowercase_ext
        && let Some(pos) = clean_str.rfind('.')
    {
        let (base, ext) = clean_str.split_at(pos);
        if !base.is_empty() {
            // to handle the case where this is a hidden file
            clean_str = format!("{}{}", base, ext.to_lowercase());
        }
    }

    // Apply any replacement rules
    if !opts.replacers.is_empty() {
        for replacer in &opts.replacers {
            clean_str = clean_str.replace(&replacer.from, &replacer.to);
        }
    }

    // If nothing changed, return None to indicate no change needed
    if clean_str == name {
        return None;
    }

    Some(PathBuf::from(clean_str))
}

fn get_cleaning_options(args: env::Args) -> Result<ArgParseOutcomes, RyddErr> {
    let mut opts = CleaningOptions::default();
    let mut path = None;
    let mut args = args.skip(1);

    while let Some(arg) = args.next() {
        match Argument::parse(&arg, &mut args)? {
            // Get any replacement rules
            Argument::Replace(arg) => {
                opts.replacers.push(Replacer::from_str(&arg)?);
            }
            // Execute, not dry run
            Argument::Execute => {
                // turn off dry run
                opts.dry_run = false;
            }
            Argument::LowercaseExt => {
                opts.lowercase_ext = true;
            }
            Argument::NoTrim => {
                opts.trim_whitespace = false;
            }
            Argument::Help => {
                return Ok(ArgParseOutcomes::QuitAndPrintUsage);
            }
            // Get the path to start cleaning from, should be last
            Argument::Path(arg) => {
                if arg == Path::new(".") || arg == Path::new("..") {
                    return Err(ConfigErr::InvalidArgument("can't rename current directory".to_string()).into())
                }
                path = Some(arg);
            }
        }
    }

    let path = path.ok_or(ConfigErr::InvalidArgument(
        "invalid path provided".to_string(),
    ))?;

    Ok(ArgParseOutcomes::ParsedArgs(path, opts))
}

fn rename_last_path_component(path: &Path, opts: &CleaningOptions) -> Result<(), RyddErr> {
    fs::symlink_metadata(path).map_err(|e| FileErr::CantRead(PathBuf::from(path), e))?;

    let os_path_str_ending = path
        .file_name()
        .ok_or(FileErr::InvalidPath(PathBuf::from(path)))?;

    let Some(path_str_ending) = os_path_str_ending.to_str() else {
        return Err(FileErr::InvalidPath(PathBuf::from(path)).into());
    };

    // Clean the last part of the path only
    let Some(clean_path_end) = clean_name(path_str_ending, opts) else {
        return Ok(());
    };

    let new_path = path.with_file_name(&clean_path_end);

    if fs::symlink_metadata(&new_path).is_ok() {
        return Err(FileErr::IoError(format!(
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

fn find_all_files(path: &PathBuf, _opts: &CleaningOptions) -> Result<Vec<PathBuf>, RyddErr> {
    let mut files: Vec<PathBuf> = Vec::new();

    let starting_metadata =
        fs::symlink_metadata(path).map_err(|e| FileErr::CantRead(PathBuf::from(path), e))?;

    if starting_metadata.is_file() {
        files.push(path.clone());
        return Ok(files);
    }

    if starting_metadata.is_dir() {
        files.push(path.clone());
        // find all files in all dirs
        for entry in fs::read_dir(path)
            .map_err(|e| FileErr::IoError(format!("could not read directory {:?}: {}", path, e)))?
        {
            match entry {
                Ok(entry) => {
                    let discovered_path = entry.path();
                    if discovered_path.is_dir() && !discovered_path.is_symlink() {
                        files.extend(find_all_files(&discovered_path, _opts)?)
                    } else {
                        files.push(discovered_path.clone())
                    }
                }
                Err(err) => {
                    return Err(FileErr::CantRead(PathBuf::from(path), err).into());
                }
            }
        }
    }

    Ok(files)
}

fn run() -> Result<(), RyddErr> {
    match get_cleaning_options(env::args())? {
        ArgParseOutcomes::ParsedArgs(path, opts) => {
            let mut files = find_all_files(&path, &opts)?;

            files.sort_by_key(|file| Reverse(file.components().count()));

            for file in files {
                rename_last_path_component(&file, &opts)?;
            }
        }
        ArgParseOutcomes::QuitAndPrintUsage => print_usage(),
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
