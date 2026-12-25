// SPDX-License-Identifier: MPL-2.0
//! LayerExDraw.cpp @ dec49af9: drawing and view transforms are independent.
//! The PNG preview allows Image consumers to open a recording without a
//! platform metafile decoder. Pure vector records retain their geometry.
use super::*;
use crysirror_core::image_processing::ImageInput;
use crysirror_image::vector_record::Recording;

pub(super) fn stage(
    rt: &Rt,
    h: ObjectHandle,
    nodes: &[VectorNode],
    source: Option<&Source>,
) -> Result<Option<Recording>> {
    let Some(mut record) = rt.host().draws.records.get(&h.0).cloned() else {
        return Ok(None);
    };
    let bitmap = match source {
        Some(Source::Asset(img)) => Some((img.input.clone(), img.size)),
        Some(Source::Layer(src, size)) => Some((crate::image_api::input(rt, *src)?, *size)),
        None => None,
    };
    record
        .append(nodes.to_vec(), bitmap, rt.host().draws.layers[&h.0].view)
        .map_err(err)?;
    Ok(Some(record))
}

fn size(rt: &Rt, h: ObjectHandle) -> Result<[u32; 2]> {
    let l = rt.host().layer(h)?;
    if !l.has_image {
        return Err(err("record requires a drawable layer"));
    }
    Ok([l.image_width as u32, l.image_height as u32])
}
pub(super) fn redraw(rt: &mut Rt, h: ObjectHandle) -> Result<bool> {
    let Some(rec) = rt.host().draws.records.get(&h.0) else {
        return Ok(false);
    };
    let input = rec
        .replay(size(rt, h)?, rt.host().draws.layers[&h.0].view)
        .map_err(err)?;
    crate::image_api::queue_chain(rt, h, input, vec![])?;
    Ok(true)
}
fn image(rt: &mut Rt, h: ObjectHandle) -> Result<Variant> {
    let Some(rec) = rt.host().draws.records.get(&h.0) else {
        return Ok(Variant::Void);
    };
    let size = size(rt, h)?;
    let input = rec.replay(size, IDENTITY).map_err(err)?;
    classes::budget(rt.host().draws.images.len(), "Image")?;
    let obj = rt.alloc_ordinary_object();
    let flavor = rt.host().draws.flavor;
    let img = Img {
        path: format!("record://{}", obj.0),
        size,
        orientation: IDENTITY,
        dpi: None,
        input,
    };
    classes::new_image(rt, obj, Some(img), flavor);
    Ok(Variant::Object(obj))
}
pub(super) fn install(rt: &mut Rt, layer: ObjectHandle, flavor: Flavor) {
    rt.register_object_native(layer, "getRecordImage", |rt: &mut Rt, t, _| {
        let h = this_of(rt, t, "getRecordImage")?;
        image(rt, h)
    });
    if flavor != Flavor::Gdi {
        return;
    }
    crate::natives::methods(
        rt,
        layer,
        &[
            ("redrawRecord", |rt, t, _| {
                let h = this_of(rt, t, "redrawRecord")?;
                Ok(Variant::Integer(redraw(rt, h)? as i64))
            }),
            ("saveRecord", |rt, t, a| {
                let h = this_of(rt, t, "saveRecord")?;
                let name = crate::natives::string(&a, 0, "saveRecord")?;
                let Some(rec) = rt.host().draws.records.get(&h.0).cloned() else {
                    return Ok(Variant::Integer(0));
                };
                let input = rec.replay(size(rt, h)?, IDENTITY).map_err(err)?;
                crate::image_api::save_record(rt, h, name, rec, input)
            }),
            ("loadRecord", |rt, t, a| {
                let h = this_of(rt, t, "loadRecord")?;
                let name = crate::natives::string(&a, 0, "loadRecord")?;
                let Ok(bytes) = rt.host().storage()?.read_named(&name) else {
                    return Ok(Variant::Integer(0));
                };
                let Ok(record) = Recording::load(bytes) else {
                    return Ok(Variant::Integer(0));
                };
                let view = data(rt, h)?.view;
                let input = record.replay(size(rt, h)?, view).map_err(err)?;
                crate::image_api::queue_chain(rt, h, input, vec![])?;
                rt.host_mut().draws.records.insert(h.0, record);
                // The reference returns false even when it has redrawn the image.
                Ok(Variant::Integer(0))
            }),
        ],
    );
}
