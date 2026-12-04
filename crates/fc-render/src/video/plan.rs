//! Where a render's files go (MO23.3): the name each output module gets, and what happens when the file exists
//! (ask, replace, keep both or skip).

use super::Job;
use fc_core::motion::composition::Composition;
use fc_core::motion::output::{self, ExportFormat, NameFacts, Overwrite};
use std::path::{Path, PathBuf};

/// Most numbers tried when keeping both files (`name-2` … `name-999`).
const MAX_RENAMES: u32 = 999;

/// One output module before it is written.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Planned {
    pub format: ExportFormat,
    /// The file, or the folder of a PNG sequence.
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    /// The file already existed and the rule said to keep it: nothing is written.
    pub is_skipped: bool,
}

/// The modules of `job` with the names its template makes, before the overwrite rule looks at the disk.
pub(super) fn plan(job: &Job, composition: &Composition, frame_size: fc_core::V2, date: &str) -> Vec<Planned> {
    job.formats
        .iter()
        .map(|format| {
            let (width, height) =
                output::render_size(frame_size.x, frame_size.y, job.scale, job.options.fixed_size, *format);
            let frame_name = job.doc.item(composition.frame).map_or("", |frame| frame.name.as_str());
            let facts = NameFacts {
                composition: &composition.name,
                frame: frame_name,
                format: *format,
                width,
                height,
                fps: composition.fps,
                scale: job.scale,
                date,
            };
            let name = output::module_file_name(job.options.name.as_deref(), &facts);
            Planned { format: *format, path: job.folder.join(name), width, height, is_skipped: false }
        })
        .collect()
}

/// The files that already exist among `planned`, in order.
pub(super) fn existing(planned: &[Planned]) -> Vec<PathBuf> {
    planned.iter().filter(|module| module.path.exists()).map(|module| module.path.clone()).collect()
}

/// Applies `rule` to the modules whose file exists: `Replace` writes over it, `Rename` picks the first free
/// `name-2`, `Skip` marks it skipped. `Ask` refuses, naming the files, so nothing is written before someone decides.
pub(super) fn resolve(planned: Vec<Planned>, rule: Overwrite) -> Result<Vec<Planned>, String> {
    let taken = existing(&planned);
    if taken.is_empty() {
        return Ok(planned);
    }
    match rule {
        Overwrite::Replace => Ok(planned),
        Overwrite::Ask => {
            let names: Vec<String> = taken.iter().map(|path| file_label(path)).collect();
            Err(format!(
                "{} already exists. Choose what to do: replace it, keep both (rename) or skip",
                names.join(", ")
            ))
        }
        Overwrite::Skip => Ok(planned
            .into_iter()
            .map(|module| Planned { is_skipped: module.path.exists(), ..module })
            .collect()),
        Overwrite::Rename => planned
            .into_iter()
            .map(|module| {
                if !module.path.exists() {
                    return Ok(module);
                }
                let path = free_name(&module.path)?;
                Ok(Planned { path, ..module })
            })
            .collect(),
    }
}

fn file_label(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// `name-2.mp4` for `name.mp4` (the number goes before the extension; a PNG sequence's folder gets it at the end),
/// the first that doesn't exist.
fn free_name(path: &Path) -> Result<PathBuf, String> {
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let extension = path.extension().map(|extension| extension.to_string_lossy().into_owned());
    for number in 2..=MAX_RENAMES {
        let name = match &extension {
            Some(extension) => format!("{stem}-{number}.{extension}"),
            None => format!("{stem}-{number}"),
        };
        let candidate = path.with_file_name(name);
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(format!("{} and its {MAX_RENAMES} numbered copies exist; delete some", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(path: &Path) -> Planned {
        Planned { format: ExportFormat::Mp4, path: path.to_owned(), width: 2, height: 2, is_skipped: false }
    }

    #[test]
    fn the_rules_replace_keep_both_skip_and_ask_when_the_file_exists() {
        let dir = tempfile::tempdir().unwrap();
        let taken = dir.path().join("card.mp4");
        std::fs::write(&taken, b"x").unwrap();
        std::fs::write(dir.path().join("card-2.mp4"), b"x").unwrap();
        let fresh = dir.path().join("other.mp4");
        let planned = vec![module(&taken), module(&fresh)];

        let replaced = resolve(planned.clone(), Overwrite::Replace).unwrap();
        assert_eq!(replaced, planned, "replace changes nothing");
        let renamed = resolve(planned.clone(), Overwrite::Rename).unwrap();
        assert_eq!(renamed[0].path, dir.path().join("card-3.mp4"), "the first free number");
        assert_eq!(renamed[1].path, fresh);
        let skipped = resolve(planned.clone(), Overwrite::Skip).unwrap();
        assert_eq!((skipped[0].is_skipped, skipped[1].is_skipped), (true, false));
        let asked = resolve(planned, Overwrite::Ask).unwrap_err();
        assert!(asked.contains("card.mp4") && !asked.contains("other.mp4"), "{asked}");
    }

    #[test]
    fn without_a_file_in_the_way_every_rule_agrees() {
        let dir = tempfile::tempdir().unwrap();
        let planned = vec![module(&dir.path().join("a.mp4"))];
        for rule in Overwrite::ALL {
            assert_eq!(resolve(planned.clone(), rule).unwrap(), planned);
        }
    }

    #[test]
    fn a_png_sequence_folder_is_numbered_at_the_end() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("card-png")).unwrap();
        assert_eq!(free_name(&dir.path().join("card-png")).unwrap(), dir.path().join("card-png-2"));
    }
}
