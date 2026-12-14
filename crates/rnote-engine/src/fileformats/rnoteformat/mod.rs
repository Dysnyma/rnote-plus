//! Loading and saving Rnote's `.rnote` file format
//!
//! Older formats can be added, with the naming scheme `RnoteFileMaj<X>Min<Y>`,
//! where X: semver major, Y: semver minor version.
//!
//! Then [TryFrom] can be implemented to allow conversions and chaining from older to newer versions.

// Modules
pub(crate) mod maj0min13;
pub(crate) mod maj0min15;
pub(crate) mod maj0min5patch8;
pub(crate) mod maj0min5patch9;
pub(crate) mod maj0min6;
pub(crate) mod maj0min9;

// Imports
use self::maj0min5patch8::RnoteFileMaj0Min5Patch8;
use self::maj0min5patch9::RnoteFileMaj0Min5Patch9;
use self::maj0min6::RnoteFileMaj0Min6;
use self::maj0min9::RnoteFileMaj0Min9;
use self::maj0min13::RnoteFileMaj0Min13;
use self::maj0min15::RnoteFileMaj0Min15;

use super::{FileFormatLoader, FileFormatSaver};
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use tracing::debug;

/// Compress bytes with gzip.
fn compress_to_gzip(to_compress: &[u8]) -> Result<Vec<u8>, anyhow::Error> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::<u8>::new(), flate2::Compression::new(5));
    encoder.write_all(to_compress)?;
    Ok(encoder.finish()?)
}

/// Decompress from gzip.
fn decompress_from_gzip(compressed: &[u8]) -> Result<Vec<u8>, anyhow::Error> {
    // Optimization for the gzip format, defined by RFC 1952
    // capacity of the vector defined by the size of the uncompressed data
    // given in little endian format, by the last 4 bytes of "compressed"
    //
    //   ISIZE (Input SIZE)
    //     This contains the size of the original (uncompressed) input data modulo 2^32.
    let mut bytes: Vec<u8> = {
        let mut decompressed_size: [u8; 4] = [0; 4];
        let idx_start = compressed
            .len()
            .checked_sub(4)
            // only happens if the file has less than 4 bytes
            .ok_or_else(|| {
                anyhow::anyhow!("Invalid file")
                    .context("Failed to get the size of the decompressed data")
            })?;
        decompressed_size.copy_from_slice(&compressed[idx_start..]);
        // u32 -> usize to avoid issues on 32-bit architectures
        // also more reasonable since the uncompressed size is given by 4 bytes
        Vec::with_capacity((u32::from_le_bytes(decompressed_size) as usize).min(16 * 1024 * 1024))
    };

    let mut decoder = flate2::read::MultiGzDecoder::new(compressed);
    decoder.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The rnote file wrapper.
///
/// Used to extract and match the version up front, before deserializing the data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename = "rnotefile_wrapper", deny_unknown_fields)]
struct RnotefileWrapper {
    #[serde(rename = "version")]
    version: semver::Version,
    #[serde(rename = "data")]
    data: ijson::IValue,
}

/// The Rnote file in the newest format version.
///
/// This struct exists to allow for upgrading older versions before loading the file in.
pub type RnoteFile = RnoteFileMaj0Min15;

impl RnoteFile {
    pub const SEMVER: &'static str = crate::utils::crate_version();
}

impl FileFormatLoader for RnoteFile {
    fn load_from_bytes(bytes: &[u8]) -> anyhow::Result<Self> {
        let wrapper = serde_json::from_slice::<RnotefileWrapper>(
            &decompress_from_gzip(bytes).context("decompressing bytes failed.")?,
        )
        .context("deserializing RnotefileWrapper from bytes failed.")?;
        debug!("loading rnote file v'{}'", wrapper.version);
        // The writer deliberately emits 0.14.2. Never down-convert a future schema implicitly.
        anyhow::ensure!(
            wrapper.version <= semver::Version::new(0, 15, 0) && wrapper.version.pre.is_empty(),
            "Unsupported Rnote version {}. Open with the original writer to preserve all data.",
            wrapper.version
        );
        if wrapper.version >= semver::Version::new(0, 5, 10) {
            let data = wrapper
                .data
                .as_object()
                .context("expected Rnote data object")?;
            anyhow::ensure!(
                data.len() == 1,
                "Unknown Rnote data fields; cannot safely edit"
            );
            let snapshot = data
                .get("engine_snapshot")
                .and_then(|s| s.as_object())
                .context("Missing engine snapshot")?;
            for field in [
                "document",
                "camera",
                "stroke_components",
                "chrono_components",
                "chrono_counter",
            ] {
                if field == "camera" && wrapper.version < semver::Version::new(0, 9, 0) {
                    anyhow::ensure!(
                        snapshot.get(field).is_none(),
                        "Legacy migration would overwrite camera data"
                    );
                    continue;
                }
                anyhow::ensure!(
                    snapshot.get(field).is_some(),
                    "Incomplete Rnote snapshot: missing {field}"
                );
            }
        }

        // Conversions for older file format versions happen here
        if semver::VersionReq::parse(">=0.15.0")
            .unwrap()
            .matches(&wrapper.version)
        {
            ijson::from_value::<RnoteFileMaj0Min15>(&wrapper.data)
                .context("deserializing RnoteFileMaj0Min15 failed.")
        } else if semver::VersionReq::parse(">=0.13.0")
            .unwrap()
            .matches(&wrapper.version)
        {
            ijson::from_value::<RnoteFileMaj0Min13>(&wrapper.data)
                .context("deserializing RnoteFileMaj0Min13 failed.")
                .and_then(RnoteFileMaj0Min15::try_from)
                .context("converting RnoteFileMaj0Min13 to newest file version failed.")
        } else if semver::VersionReq::parse(">=0.9.0")
            .unwrap()
            .matches(&wrapper.version)
        {
            ijson::from_value::<RnoteFileMaj0Min9>(&wrapper.data)
                .context("deserializing RnoteFileMaj0Min9 failed.")
                .and_then(RnoteFileMaj0Min13::try_from)
                .and_then(RnoteFileMaj0Min15::try_from)
                .context("converting RnoteFileMaj0Min9 to newest file version failed.")
        } else if semver::VersionReq::parse(">=0.5.10")
            .unwrap()
            .matches(&wrapper.version)
        {
            ijson::from_value::<RnoteFileMaj0Min6>(&wrapper.data)
                .context("deserializing RnoteFileMaj0Min6 failed.")
                .and_then(RnoteFileMaj0Min9::try_from)
                .and_then(RnoteFileMaj0Min13::try_from)
                .and_then(RnoteFileMaj0Min15::try_from)
                .context("converting RnoteFileMaj0Min6 to newest file version failed.")
        } else if semver::VersionReq::parse(">=0.5.9")
            .unwrap()
            .matches(&wrapper.version)
        {
            ijson::from_value::<RnoteFileMaj0Min5Patch9>(&wrapper.data)
                .context("deserializing RnoteFileMaj0Min5Patch9 failed.")
                .and_then(RnoteFileMaj0Min6::try_from)
                .and_then(RnoteFileMaj0Min9::try_from)
                .and_then(RnoteFileMaj0Min13::try_from)
                .and_then(RnoteFileMaj0Min15::try_from)
                .context("converting RnoteFileMaj0Min5Patch9 to newest file version failed.")
        } else if semver::VersionReq::parse(">=0.5.0")
            .unwrap()
            .matches(&wrapper.version)
        {
            ijson::from_value::<RnoteFileMaj0Min5Patch8>(&wrapper.data)
                .context("deserializing RnoteFileMaj0Min5Patch8 failed")
                .and_then(RnoteFileMaj0Min5Patch9::try_from)
                .and_then(RnoteFileMaj0Min6::try_from)
                .and_then(RnoteFileMaj0Min9::try_from)
                .and_then(RnoteFileMaj0Min13::try_from)
                .and_then(RnoteFileMaj0Min15::try_from)
                .context("converting RnoteFileMaj0Min5Patch8 to newest file version failed.")
        } else {
            Err(anyhow::anyhow!(
                "failed to load rnote file from bytes, unsupported version: {}.",
                wrapper.version
            ))
        }
    }
}

impl FileFormatSaver for RnoteFile {
    fn save_as_bytes(&self, _file_name: &str) -> anyhow::Result<Vec<u8>> {
        // Rnote 0.14 accepts newer wrapper versions but silently defaults missing
        // legacy transforms to the identity. Write the supported legacy layout so
        // opening and saving in that release preserves page and stroke positions.
        let legacy = RnoteFileMaj0Min13::try_from(self)
            .context("converting Rnote transforms to the 0.14 file format failed")?;
        let wrapper = RnotefileWrapper {
            version: semver::Version::new(0, 14, 2),
            data: ijson::to_value(&legacy).context("converting RnoteFile to JSON value failed.")?,
        };
        let compressed = compress_to_gzip(
            &serde_json::to_vec(&wrapper).context("Serializing RnoteFileWrapper failed.")?,
        )
        .context("compressing bytes failed.")?;

        Ok(compressed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;
    use crate::engine::EngineSnapshot;
    use futures::executor::block_on;
    use p2d::math::Vector2;

    const LEGACY: &[u8] = include_bytes!("../../../../../misc/file-tests/v0-14-2-test.rnote");
    const MODERN: &[u8] = include_bytes!("../../../../../misc/file-tests/v0-15-0-test.rnote");

    // The 0.14 rectangle ignores the 0.15 field and defaults the missing transform.
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct LegacyImageRectangle {
        transform: LegacyImageTransform,
    }

    #[derive(Deserialize)]
    struct LegacyImageTransform {
        affine: [f64; 9],
    }

    impl Default for LegacyImageTransform {
        fn default() -> Self {
            Self {
                affine: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            }
        }
    }

    fn offsets_seen_by_legacy_reader(data: &ijson::IValue) -> Vec<[f64; 2]> {
        data["engine_snapshot"]["stroke_components"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|slot| slot["value"].as_object()?.get("vectorimage"))
            .map(|image| {
                let rectangle =
                    ijson::from_value::<LegacyImageRectangle>(&image["rectangle"]).unwrap();
                [rectangle.transform.affine[6], rectangle.transform.affine[7]]
            })
            .collect()
    }

    #[test]
    fn modern_file_saves_with_legacy_stroke_positions() {
        let modern = RnoteFile::load_from_bytes(MODERN).unwrap();
        let saved = modern.save_as_bytes("compatibility.rnote").unwrap();
        let wrapper = |bytes| {
            serde_json::from_slice::<RnotefileWrapper>(&decompress_from_gzip(bytes).unwrap())
                .unwrap()
        };
        let saved_wrapper = wrapper(&saved);
        let legacy_wrapper = wrapper(LEGACY);
        assert_eq!(saved_wrapper.version, legacy_wrapper.version);
        assert_eq!(
            offsets_seen_by_legacy_reader(&wrapper(MODERN).data),
            [[0.0, 0.0], [0.0, 0.0]]
        );
        assert_eq!(
            offsets_seen_by_legacy_reader(&saved_wrapper.data),
            [[675.784, 126.509], [567.789, 1044.93]]
        );

        // The fixtures have matching strokes, including two positioned SVGs, a bitmap and text.
        // Their saved viewports may differ.
        let strokes = |data: ijson::IValue| data["engine_snapshot"]["stroke_components"].clone();
        assert!(strokes(saved_wrapper.data) == strokes(legacy_wrapper.data));
        let reopened = RnoteFile::load_from_bytes(&saved).unwrap();
        assert!(reopened.engine_snapshot == modern.engine_snapshot);
    }

    #[test]
    fn viewport_and_dpi_changes_preserve_saved_strokes() {
        let snapshot = block_on(EngineSnapshot::load_from_rnote_bytes(MODERN.to_vec())).unwrap();
        let mut engine = Engine::default();
        let _ = engine.load_snapshot(snapshot);
        let stroke_positions = ijson::to_value(&engine.take_snapshot().stroke_components).unwrap();

        for (scale, size) in [(1.0, [1920.0, 1080.0]), (2.0, [1280.0, 720.0])] {
            let _ = engine.camera.set_size(Vector2::from_array(size));
            let _ = engine.set_scale_factor(scale);
            let bytes = block_on(engine.save_as_rnote_bytes("dpi.rnote".to_owned()))
                .unwrap()
                .unwrap();
            let reopened = block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
            assert!(ijson::to_value(&reopened.stroke_components).unwrap() == stroke_positions);
        }
    }

    fn altered(bytes: &[u8], change: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
        let mut value = serde_json::from_slice(&decompress_from_gzip(bytes).unwrap()).unwrap();
        change(&mut value);
        compress_to_gzip(&serde_json::to_vec(&value).unwrap()).unwrap()
    }

    #[test]
    fn reject_lossy_or_incomplete_input_before_editing() {
        for version in ["0.15.1", "0.16.0", "1.0.0"] {
            let newer = altered(MODERN, |v| v["version"] = version.into());
            assert!(block_on(EngineSnapshot::load_from_rnote_bytes(newer)).is_err());
        }
        let slot =
            serde_json::from_slice::<serde_json::Value>(&decompress_from_gzip(MODERN).unwrap())
                .unwrap()["data"]["engine_snapshot"]["stroke_components"]
                .as_array()
                .unwrap()
                .iter()
                .position(|entry| entry["value"]["textstroke"].is_object())
                .unwrap();
        for bytes in [MODERN, LEGACY] {
            let nested = altered(bytes, |v| {
                v["data"]["engine_snapshot"]["stroke_components"][slot]["value"]["textstroke"]["extension"] =
                    true.into();
            });
            // Plain typed deserialization would accept this and silently drop the extension.
            let file = RnoteFile::load_from_bytes(&nested).unwrap();
            let previous: EngineSnapshot = ijson::from_value(&file.engine_snapshot).unwrap();
            let rewritten = serde_json::to_value(previous).unwrap();
            let text = &rewritten["stroke_components"][slot]["value"]["textstroke"];
            assert!(text.is_object() && text.get("extension").is_none());
            for input in [
                nested,
                altered(bytes, |v| v["future"] = true.into()),
                altered(bytes, |v| v["data"]["pages"] = true.into()),
                altered(bytes, |v| {
                    v["data"]["engine_snapshot"]["plugin"] = true.into()
                }),
                altered(bytes, |v| {
                    v["data"]["engine_snapshot"]["document"]["extra"] = true.into()
                }),
                altered(bytes, |v| {
                    v["data"]["engine_snapshot"]
                        .as_object_mut()
                        .unwrap()
                        .remove("stroke_components");
                }),
                altered(bytes, |v| {
                    v["data"]["engine_snapshot"]["stroke_components"][slot]["value"] =
                        serde_json::json!({"unknown":{}})
                }),
                bytes[..bytes.len() - 1].to_vec(),
            ] {
                assert!(block_on(EngineSnapshot::load_from_rnote_bytes(input)).is_err());
            }
        }
        let ambiguous = altered(LEGACY, |v| {
            v["data"]["engine_snapshot"]["stroke_components"][slot]["value"]["textstroke"]["transform"]
                ["extension"] = 1.into()
        });
        assert!(block_on(EngineSnapshot::load_from_rnote_bytes(ambiguous)).is_err());
    }

    #[test]
    fn historical_samples_open_edit_and_roundtrip() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../misc/file-tests");
        for path in std::fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "rnote"))
        {
            let bytes = std::fs::read(&path).unwrap();
            let snapshot = block_on(EngineSnapshot::load_from_rnote_bytes(bytes))
                .unwrap_or_else(|err| panic!("{path:?}: {err:#}"));
            let mut engine = Engine::default();
            let _ = engine.load_snapshot(snapshot);
            let key = engine.store.keys_sorted_chrono()[0];
            engine
                .store
                .translate_strokes(&[key], Vector2::new(10., 5.));
            engine.store.update_geometry_for_stroke(key);
            let expected = engine.take_snapshot();
            let saved = block_on(engine.save_as_rnote_bytes("test.rnote".into()))
                .unwrap()
                .unwrap();
            let reopened = block_on(EngineSnapshot::load_from_rnote_bytes(saved)).unwrap();
            assert!(
                ijson::to_value(&expected.stroke_components).unwrap()
                    == ijson::to_value(&reopened.stroke_components).unwrap(),
                "{path:?}"
            );
            assert!(
                ijson::to_value(&expected.chrono_components).unwrap()
                    == ijson::to_value(&reopened.chrono_components).unwrap()
            );
        }
    }
}
