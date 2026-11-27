use super::case_geometry::PrintableCasePart;
use crate::error::{ColdShelfError, Result};
use lib3mf::{BuildItem, Mesh, Model, Object, Triangle, Vertex};
use std::io::Cursor;

pub(super) fn serialize_3mf(parts: &[PrintableCasePart]) -> Result<Vec<u8>> {
    let mut model = Model::new();
    model.unit = "millimeter".into();
    let mut next_x = 0.0_f64;
    for (index, part) in parts.iter().enumerate() {
        let mut mesh = Mesh::new();
        mesh.vertices = part
            .vertices_mm
            .iter()
            .map(|p| Vertex::new(p[0] as f64, p[1] as f64, p[2] as f64))
            .collect();
        mesh.triangles = part
            .triangles
            .iter()
            .map(|t| Triangle::new(t[0] as usize, t[1] as usize, t[2] as usize))
            .collect();
        let mut object = Object::new(index + 1);
        object.name = Some(part.name.clone());
        object.mesh = Some(mesh);
        model.resources.objects.push(object);
        let min_x = part
            .vertices_mm
            .iter()
            .map(|v| v[0] as f64)
            .fold(f64::INFINITY, f64::min);
        let max_x = part
            .vertices_mm
            .iter()
            .map(|v| v[0] as f64)
            .fold(f64::NEG_INFINITY, f64::max);
        let min_y = part
            .vertices_mm
            .iter()
            .map(|v| v[1] as f64)
            .fold(f64::INFINITY, f64::min);
        let mut item = BuildItem::new(index + 1);
        item.transform = Some([
            1.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0,
            1.0,
            next_x - min_x,
            -min_y,
            0.0,
        ]);
        model.build.items.push(item);
        next_x += max_x - min_x + 5.0;
    }
    let cursor = model.to_writer(Cursor::new(Vec::new())).map_err(|error| {
        ColdShelfError::Io(std::io::Error::other(format!("3MF export failed: {error}")))
    })?;
    Ok(cursor.into_inner())
}
