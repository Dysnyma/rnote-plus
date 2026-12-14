// Imports
use crate::fileformats::rnoteformat::maj0min13::RnoteFileMaj0Min13;
use anyhow::anyhow;
use ijson::IValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RnoteFileMaj0Min15 {
    /// A snapshot of the engine.
    #[serde(rename = "engine_snapshot")]
    pub engine_snapshot: ijson::IValue,
}

impl TryFrom<RnoteFileMaj0Min13> for RnoteFileMaj0Min15 {
    type Error = anyhow::Error;

    fn try_from(mut value: RnoteFileMaj0Min13) -> Result<Self, Self::Error> {
        convert_snapshot_transforms(&mut value.engine_snapshot, convert_transform_to_affine)?;
        Ok(Self {
            engine_snapshot: value.engine_snapshot,
        })
    }
}

impl TryFrom<&RnoteFileMaj0Min15> for RnoteFileMaj0Min13 {
    type Error = anyhow::Error;

    fn try_from(value: &RnoteFileMaj0Min15) -> Result<Self, Self::Error> {
        let mut engine_snapshot = value.engine_snapshot.clone();
        convert_snapshot_transforms(&mut engine_snapshot, convert_affine_to_transform)?;
        Ok(Self { engine_snapshot })
    }
}

fn convert_snapshot_transforms(
    engine_snapshot: &mut IValue,
    convert: fn(&mut IValue) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let engine_snapshot = engine_snapshot
        .as_object_mut()
        .ok_or(anyhow!("engine snapshot is not a JSON object."))?;

    for comp in engine_snapshot
        .get_mut("stroke_components")
        .ok_or(anyhow!(
            "engine snapshot does not contain 'stroke_components'."
        ))?
        .as_array_mut()
        .ok_or(anyhow!("stroke components is not a JSON array."))?
        .iter_mut()
    {
        let value = comp
            .as_object_mut()
            .ok_or(anyhow!("stroke component is not a JSON object."))?
            .get_mut("value")
            .ok_or(anyhow!("stroke component does not contain 'value'."))?;
        if value.is_null() {
            continue;
        }
        if let Some(shapestroke) = value
            .as_object_mut()
            .ok_or(anyhow!("value is not a JSON object."))?
            .get_mut("shapestroke")
        {
            let shape = shapestroke
                .as_object_mut()
                .ok_or(anyhow!("shapestroke is not a JSON object."))?
                .get_mut("shape")
                .ok_or(anyhow!("shapestroke does not contain 'shape'."))?;

            if let Some(rect) = shape
                .as_object_mut()
                .ok_or(anyhow!("shape is not a JSON object."))?
                .get_mut("rect")
            {
                convert(rect)?;
            } else if let Some(ellipse) = shape
                .as_object_mut()
                .ok_or(anyhow!("shape is not a JSON object."))?
                .get_mut("ellipse")
            {
                convert(ellipse)?;
            }
        } else if let Some(textstroke) = value
            .as_object_mut()
            .ok_or(anyhow!("value is not a JSON object."))?
            .get_mut("textstroke")
        {
            convert(textstroke)?;
        } else if let Some(vectorimage) = value
            .as_object_mut()
            .ok_or(anyhow!("value is not a JSON object."))?
            .get_mut("vectorimage")
        {
            convert(
                vectorimage
                    .as_object_mut()
                    .ok_or(anyhow!("vectorimage is not a JSON object."))?
                    .get_mut("rectangle")
                    .ok_or(anyhow!("vectorimage does not contain 'rectangle'."))?,
            )?;
        } else if let Some(bitmapimage) = value
            .as_object_mut()
            .ok_or(anyhow!("value is not a JSON object."))?
            .get_mut("bitmapimage")
        {
            let bitmapimage = bitmapimage
                .as_object_mut()
                .ok_or(anyhow!("bitmapimage is not a JSON object."))?;

            convert(
                bitmapimage
                    .get_mut("image")
                    .ok_or(anyhow!("bitmapimage does not contain 'image'."))?
                    .as_object_mut()
                    .ok_or(anyhow!("image is not a JSON object."))?
                    .get_mut("rectangle")
                    .ok_or(anyhow!("image does not contain 'rectangle'."))?,
            )?;
            convert(
                bitmapimage
                    .get_mut("rectangle")
                    .ok_or(anyhow!("bitmapimage does not contain 'rectangle'."))?,
            )?;
        }
    }

    Ok(())
}

/// Converts a "object->transform->nalgebra-affine" to "object->(glamx-)affine"
fn convert_transform_to_affine(obj: &mut IValue) -> anyhow::Result<()> {
    let obj = obj
        .as_object_mut()
        .ok_or(anyhow!("supplied value is not a JSON object."))?;
    let transform = obj
        .remove("transform")
        .ok_or(anyhow!("rect does not contain 'transform'."))?;
    let transform = transform
        .as_object()
        .ok_or(anyhow!("transform is not a JSON object."))?;
    anyhow::ensure!(
        transform.len() == 1 && obj.get("affine").is_none(),
        "Ambiguous or extended legacy transform"
    );
    let affine = transform
        .get("affine")
        .ok_or(anyhow!("transform does not contain 'affine'."))?
        .as_array()
        .ok_or(anyhow!("affine not an array."))?;

    anyhow::ensure!(
        affine.len() == 9
            && [2, 5, 8].map(|i| affine.get(i).and_then(|v| v.to_f64()))
                == [Some(0.), Some(0.), Some(1.)],
        "Unsupported or incomplete homogeneous transform"
    );
    obj.insert(
        "affine",
        vec![
            #[allow(clippy::get_first)]
            affine
                .get(0)
                .cloned()
                .ok_or(anyhow!("affine does not have value at index 0"))?,
            affine
                .get(1)
                .cloned()
                .ok_or(anyhow!("affine does not have value at index 1"))?,
            affine
                .get(3)
                .cloned()
                .ok_or(anyhow!("affine does not have value at index 3"))?,
            affine
                .get(4)
                .cloned()
                .ok_or(anyhow!("affine does not have value at index 4"))?,
            affine
                .get(6)
                .cloned()
                .ok_or(anyhow!("affine does not have value at index 6"))?,
            affine
                .get(7)
                .cloned()
                .ok_or(anyhow!("affine does not have value at index 7"))?,
        ],
    );

    Ok(())
}

fn convert_affine_to_transform(obj: &mut IValue) -> anyhow::Result<()> {
    let obj = obj
        .as_object_mut()
        .ok_or_else(|| anyhow!("object containing an affine transform is not a JSON object"))?;
    let affine = obj
        .remove("affine")
        .ok_or_else(|| anyhow!("object is missing its affine transform"))?;
    let [xx, xy, yx, yy, tx, ty] = ijson::from_value::<[f64; 6]>(&affine)?;
    // Both formats use column-major order. The legacy matrix includes a homogeneous row.
    let mut transform = ijson::IObject::new();
    transform.insert("affine", vec![xx, xy, 0.0, yx, yy, 0.0, tx, ty, 1.0]);
    obj.insert("transform", transform);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_rotated_and_translated_matrices_in_legacy_order() {
        let mut shape = ijson::ijson!({"affine": [0.25, -0.5, 0.75, 1.5, -80.0, 320.0]});
        let modern = shape.clone();

        convert_affine_to_transform(&mut shape).unwrap();
        assert_eq!(
            shape,
            ijson::ijson!({"transform": {
                "affine": [0.25, -0.5, 0.0, 0.75, 1.5, 0.0, -80.0, 320.0, 1.0]
            }})
        );
        convert_transform_to_affine(&mut shape).unwrap();
        assert_eq!(shape, modern);
    }
}
