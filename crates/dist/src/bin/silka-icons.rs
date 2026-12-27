//! `silka-icons <icon.png> <folder>`: the icon files an installer needs, from
//! one square PNG. See `silka_dist::icons`.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [source, folder] = args.as_slice() else {
        eprintln!("usage: silka-icons <icon.png> <folder>");
        return ExitCode::from(2);
    };
    match write(Path::new(source), Path::new(folder)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("silka-icons: {e}");
            ExitCode::FAILURE
        }
    }
}

fn write(source: &Path, folder: &Path) -> Result<(), String> {
    let png = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let files = silka_dist::icons::icon_files(&png).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for file in files {
        let path = folder.join(&file.name);
        std::fs::write(&path, &file.bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("{}", path.display());
    }
    Ok(())
}
