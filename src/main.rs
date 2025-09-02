use little_exif::{exif_tag::ExifTag, metadata::Metadata};
use std::{env::args, path::Path};
use walkdir::WalkDir;

type StdRes = Result<(), Box<dyn std::error::Error>>;

const EXTS: [&str; 5] = ["jpg", "jpeg", "png", "jxl", "webp"];

#[derive(Debug)]
enum Error {
    PathDoesntExist(String),
    BadTags,
    WritingFile(std::io::Error),
    WalkDir(walkdir::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PathDoesntExist(path) => {
                write!(f, "Path doesn't exist: {}", path)
            }
            Self::BadTags => {
                write!(f, "Bad tags found")
            }
            Self::WritingFile(e) => {
                write!(f, "Writing to file: {}", e)
            }
            Self::WalkDir(e) => {
                write!(f, "Walking directory tree: {}", e)
            }
        }
    }
}

impl std::error::Error for Error {}

fn main() -> StdRes {
    let args_: Vec<_> = args().collect();
    if args_.len() < 3
        || args_.iter().any(|a| a == "--help" || a == "-h")
        || (args_[1] != "check" && args_[1] != "scrub")
    {
        let pname = &args_.first().map_or("exifchecker", |n| n);
        eprintln!("Usage: {} (check|scrub) <files or directories>", pname);
        return Err("Bad usage".into());
    }

    let paths = args_[2..]
        .iter()
        .map(|p| {
            let path = Path::new(p);
            if path.exists() {
                Ok(path)
            } else {
                Err(Error::PathDoesntExist(p.to_string()))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    match args_[1].as_str() {
        "check" => check(&paths, false).map_err(|e| e.into()),
        "scrub" => check(&paths, true).map_err(|e| e.into()),
        _ => unreachable!(),
    }
}

fn check_file(path: &Path, scrub: bool) -> Result<(), Error> {
    println!("checking {}", path.display());
    let mut failed = false;
    if path
        .extension()
        .is_some_and(|e| EXTS.contains(&e.to_str().unwrap()))
    {
        let mut meta = if let Ok(m) = Metadata::new_from_path(path) {
            m
        } else {
            // exif lib doesn't give us proper errors to match on..
            return Ok(());
        };
        for tag in meta.clone().into_iter() {
            if matches!(
                tag,
                ExifTag::GPSVersionID(_)
                    | ExifTag::GPSLatitudeRef(_)
                    | ExifTag::GPSLatitude(_)
                    | ExifTag::GPSLongitudeRef(_)
                    | ExifTag::GPSLongitude(_)
                    | ExifTag::GPSAltitudeRef(_)
                    | ExifTag::GPSAltitude(_)
                    | ExifTag::GPSSatellites(_)
                    | ExifTag::GPSStatus(_)
                    | ExifTag::GPSMeasureMode(_)
                    | ExifTag::GPSDOP(_)
                    | ExifTag::GPSSpeedRef(_)
                    | ExifTag::GPSSpeed(_)
                    | ExifTag::GPSTrackRef(_)
                    | ExifTag::GPSTrack(_)
                    | ExifTag::GPSImgDirectionRef(_)
                    | ExifTag::GPSImgDirection(_)
                    | ExifTag::GPSMapDatum(_)
                    | ExifTag::GPSDestLatitudeRef(_)
                    | ExifTag::GPSDestLatitude(_)
                    | ExifTag::GPSDestLongitudeRef(_)
                    | ExifTag::GPSDestLongitude(_)
                    | ExifTag::GPSDestBearingRef(_)
                    | ExifTag::GPSDestBearing(_)
                    | ExifTag::GPSDestDistanceRef(_)
                    | ExifTag::GPSDestDistance(_)
                    | ExifTag::GPSProcessingMethod(_)
                    | ExifTag::GPSAreaInformation(_)
                    | ExifTag::GPSDateStamp(_)
                    | ExifTag::GPSDifferential(_)
                    | ExifTag::GPSHPositioningError(_)
                    | ExifTag::GPSInfo(_)
            ) {
                if scrub {
                    meta.remove_tag(tag.clone());
                } else {
                    eprintln!("Would remove {:?} from {}", tag, path.display());
                }
                failed = true;
            }
        }
        if scrub {
            meta.write_to_file(path)
                .map_err(Error::WritingFile)?;
        } else if failed {
            return Err(Error::BadTags);
        }
    }
    Ok(())
}
fn check(paths: &[&Path], scrub: bool) -> Result<(), Error> {
    let mut failed = false;
    for p in paths {
        for p in WalkDir::new(p) {
            let p = p.map_err(Error::WalkDir)?;
            let p = p.path();
            if p.is_file() {
                match check_file(p, scrub) {
                    Ok(()) => {}
                    Err(Error::BadTags) => failed = true,
                    e @ Err(_) => return e,
                }
            }
        }
    }
    if failed && !scrub {
        return Err(Error::BadTags);
    }
    Ok(())
}
