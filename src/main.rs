use geojson::{Feature, FeatureCollection, Geometry, JsonObject};
use little_exif::{exif_tag::ExifTag, metadata::Metadata, rational::uR64};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

use clap::{Parser, Subcommand};
type StdRes = Result<(), Box<dyn std::error::Error>>;

const EXTS: [&str; 5] = ["jpg", "jpeg", "png", "jxl", "webp"];

#[derive(Debug)]
enum Error {
    WritingFile(std::io::Error),
    WalkDir(walkdir::Error),
    BadTags,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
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

#[derive(Subcommand, Debug)]
enum Command {
    /// Check the given files for GPS metadata, exiting with non-zero status if they contain any
    #[command()]
    Check {
        #[arg(help = "Files/directories to check")]
        paths: Vec<PathBuf>,
        /// Output geojson of the found GPS data, if any
        #[arg(long, short)]
        geojson: Option<PathBuf>,
    },
    /// Scrub the given files, removing GPS metadata. THIS WILL MODIFY THE FILES IN PLACE!
    #[command()]
    Scrub {
        #[arg(help = "Files/directories to check")]
        paths: Vec<PathBuf>,
    },
}
#[derive(Parser, Debug)]
#[command(about, long_about = None)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

fn main() -> StdRes {
    env_logger::init();
    log::info!("Checking paths for EXIF GPS metadata...");
    let args = Args::parse();

    match args.command {
        Command::Check { paths, geojson } => check(paths, false, geojson),
        Command::Scrub { paths } => check(paths, true, None),
    }
    .map_err(|e| e.into())
}

fn is_bad_tag(tag: &ExifTag) -> bool {
    matches!(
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
    )
}

fn dms_to_decimal(refs: &str, d: u32, m: u32, s: u32) -> f64 {
    let abs = f64::from(d) + (f64::from(m) / 60.0) + (f64::from(s) / 3600.0);
    match refs.to_uppercase().as_str() {
        "N" | "E" => abs,
        "S" | "W" => -abs,
        r => panic!("Bad lat/long ref: {}", r),
    }
}

#[derive(Default)]
struct Coords {
    lat: Option<Vec<u32>>,
    lat_ref: Option<String>,
    lng: Option<Vec<u32>>,
    lng_ref: Option<String>,
}

impl From<Coords> for Option<(f64, f64)> {
    fn from(val: Coords) -> Self {
        if let Some(lat) = val.lat
            && let Some(latref) = val.lat_ref
            && let Some(lng) = val.lng
            && let Some(lngref) = val.lng_ref
        {
            Some((
                dms_to_decimal(&lngref, lng[0], lng[1], lng[2]),
                dms_to_decimal(&latref, lat[0], lat[1], lat[2]),
            ))
        } else {
            None
        }
    }
}

fn to_geojson<'a, I>(name: String, tags: I) -> Option<Feature>
where
    I: IntoIterator<Item = &'a ExifTag> + 'a,
{
    let coords: Option<(f64, f64)> = tags
        .into_iter()
        .fold(Coords::default(), |mut c, t| {
            match t {
                ExifTag::GPSLatitudeRef(r) => c.lat_ref = Some(r.into()),
                ExifTag::GPSLatitude(l) => {
                    c.lat = Some(
                        l.iter()
                            .map(|i| <uR64 as Into<u32>>::into(i.clone()))
                            .collect::<Vec<u32>>(),
                    )
                }
                ExifTag::GPSLongitudeRef(r) => c.lng_ref = Some(r.into()),
                ExifTag::GPSLongitude(l) => {
                    c.lng = Some(
                        l.iter()
                            .map(|i| <uR64 as Into<u32>>::into(i.clone()))
                            .collect::<Vec<u32>>(),
                    )
                }
                _ => {}
            }
            c
        })
        .into();

    coords.map(|c| {
        let mut properties = JsonObject::new();
        properties.insert("name".into(), name.into());
        Feature {
            geometry: Some(Geometry::new(geojson::Value::Point(vec![c.0, c.1]))),
            properties: Some(properties),
            ..Default::default()
        }
    })
}

fn get_meta(path: &Path) -> Result<Option<Metadata>, Error> {
    if path
        .extension()
        .is_some_and(|e| EXTS.contains(&e.to_str().unwrap()))
    {
        if let Ok(m) = Metadata::new_from_path(path) {
            Ok(Some(m))
        } else {
            // exif lib doesn't give us proper errors to match on
            Ok(None)
        }
    } else {
        Ok(None)
    }
}

fn check(paths: Vec<PathBuf>, scrub: bool, geopath: Option<PathBuf>) -> Result<(), Error> {
    let mut failed: Vec<(PathBuf, Metadata)> = vec![];
    for p in paths {
        for p in WalkDir::new(p) {
            let p = p.map_err(Error::WalkDir)?;
            let p = p.path();
            if p.is_file()
                && let Some(m) = get_meta(p).unwrap()
            {
                let meta = m.clone();
                if meta.into_iter().any(is_bad_tag) {
                    failed.push((p.into(), meta));
                }
            }
        }
    }
    if scrub {
        for (p, m) in failed {
            let mut scrubbed = m.clone();
            for tag in m.into_iter() {
                if is_bad_tag(tag) {
                    scrubbed.remove_tag(tag.clone());
                }
                scrubbed.write_to_file(&p).map_err(Error::WritingFile)?;
            }
        }
        return Ok(());
    }
    if !failed.is_empty() {
        for (path, _) in &failed {
            log::error!("{} has bad tags!", path.display());
        }
        if let Some(geopath) = geopath {
            let out: FeatureCollection = failed
                .iter()
                .filter_map(|(path, tags)| to_geojson(path.display().to_string(), tags))
                .collect();
            let mut f = File::create(geopath).map_err(Error::WritingFile)?;
            f.write_all(out.to_string().as_bytes()).unwrap();
        }
        return Err(Error::BadTags);
    }
    Ok(())
}
