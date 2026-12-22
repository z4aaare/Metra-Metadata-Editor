//! Unified property model: every field the UI shows has a canonical Windows-style id and a `kind`
//! that decides how it is rendered, so `app.js` needs almost no per-format branches.
use super::{exif_write, MetadataField};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Kind { #[default] Text, Tags, Rating, Date, Number, Enum, Coordinate, Picture }

/// Windows property-system id for a field key (photos and music).
pub fn canonical_id(key: &str) -> &'static str {
    match key {
        "Title" => "System.Title", "Subject" => "System.Subject", "Rating" => "System.Rating",
        "RatingPercent" => "System.SimpleRating", "Tags" => "System.Keywords", "Comments" => "System.Comment",
        "Authors" => "System.Author", "Copyright" => "System.Copyright", "Date taken" => "System.Photo.DateTaken",
        "Date acquired" => "System.Photo.DateAcquired", "Media created" => "System.Media.DateEncoded", "Media modified" => "System.DateModified", "Program name" => "System.ApplicationName",
        "Camera maker" => "System.Photo.CameraManufacturer", "Camera model" => "System.Photo.CameraModel",
        "F-stop" => "System.Photo.FNumber", "Exposure time" => "System.Photo.ExposureTime",
        "ISO speed" => "System.Photo.ISOSpeed", "Exposure bias" => "System.Photo.ExposureBias",
        "Focal length" => "System.Photo.FocalLength", "Max aperture" => "System.Photo.MaxAperture",
        "Subject distance" => "System.Photo.SubjectDistance", "35mm focal length" => "System.Photo.FocalLengthInFilm",
        "Flash energy" => "System.Photo.FlashEnergy", "Metering mode" => "System.Photo.MeteringMode",
        "Flash mode" => "System.Photo.Flash", "Horizontal resolution" => "System.Image.HorizontalResolution",
        "Vertical resolution" => "System.Image.VerticalResolution", "Resolution unit" => "System.Image.ResolutionUnit",
        "Orientation" => "System.Photo.Orientation", "Color representation" => "System.Image.ColorSpace",
        "Exposure program" => "System.Photo.ExposureProgram", "White balance" => "System.Photo.WhiteBalance",
        "Contrast" => "System.Photo.Contrast", "Saturation" => "System.Photo.Saturation",
        "Sharpness" => "System.Photo.Sharpness", "Brightness" => "System.Photo.Brightness",
        "Digital zoom" => "System.Photo.DigitalZoom", "Light source" => "System.Photo.LightSource",
        "Camera serial number" => "System.Photo.CameraSerialNumber", "Lens maker" => "System.Photo.LensManufacturer",
        "Lens model" => "System.Photo.LensModel", "Latitude" => "System.GPS.Latitude",
        "Longitude" => "System.GPS.Longitude", "Altitude" => "System.GPS.Altitude",
        "Dimensions" => "System.Image.Dimensions", "Width" => "System.Image.HorizontalSize",
        "Height" => "System.Image.VerticalSize", "Bit depth" => "System.Image.BitDepth",
        // music
        "Artist" => "System.Music.Artist", "Album" => "System.Music.AlbumTitle", "Album artist" => "System.Music.AlbumArtist",
        "Year" => "System.Media.Year", "Track" => "System.Music.TrackNumber", "Disc" => "System.Music.PartOfSet",
        "Genre" => "System.Music.Genre", "Composer" => "System.Music.Composer", "Comment" => "System.Comment",
        "Lyrics" => "System.Music.Lyrics", "Publisher" => "System.Media.Publisher", "BPM" => "System.Music.BeatsPerMinute",
        "Key" => "System.Music.InitialKey", "ISRC" => "System.Music.ISRC", "Encoded by" => "System.Media.EncodedBy",
        "Subtitle" => "System.Media.SubTitle", "Grouping" => "System.Music.ContentGroupDescription",
        "Original artist" => "System.Music.OriginalArtist",
        _ => "",
    }
}

pub fn kind_of(key: &str, enum_keys: &HashMap<String, Vec<String>>) -> Kind {
    match key {
        "Rating" => Kind::Rating,
        "Tags" => Kind::Tags,
        "Date taken" | "Date acquired" | "Media created" | "Media modified" | "Date created" | "Date modified" => Kind::Date,
        "Latitude" | "Longitude" | "Altitude" => Kind::Coordinate,
        "Cover" => Kind::Picture,
        "RatingPercent" | "Year" | "BPM" | "ISO speed" | "F-stop" | "Exposure bias" | "Focal length" | "Max aperture"
        | "Subject distance" | "35mm focal length" | "Flash energy" | "Horizontal resolution" | "Vertical resolution"
        | "Resolution unit" | "Brightness" | "Digital zoom" | "Light source" => Kind::Number,
        k if enum_keys.contains_key(k) => Kind::Enum,
        _ => Kind::Text,
    }
}

/// Fills `id`, `kind`, `options` and `multiline` on every field.
pub fn annotate(fields: &mut [MetadataField]) {
    let opts = exif_write::field_options();
    for f in fields.iter_mut() {
        if f.id.is_empty() { f.id = canonical_id(&f.key).to_string(); }
        if f.kind == Kind::Text && f.editable { f.kind = kind_of(&f.key, &opts); }
        if f.kind == Kind::Enum { f.options = opts.get(&f.key).cloned().unwrap_or_default(); }
        f.multiline = matches!(f.key.as_str(), "Lyrics" | "Comment" | "Comments");
    }
}
