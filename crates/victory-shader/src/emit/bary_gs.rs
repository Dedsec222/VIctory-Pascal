//! Geometry shader fallback for hosts that support Shader Model 6.6 but lack
//! hardware `SV_Barycentrics` / `attributeAtVertex` (such as NVIDIA Pascal
//! GTX 10-series GPUs under the DirectX 12 Agility SDK).
//!
//! When [`super::host_barycentrics`] is `false`, [`super::lower`] rewrites:
//! - `SV_Barycentrics` reads in pixel shaders into custom 2-float interpolated
//!   inputs named `"VBARY"` (`i` at `.x`, `j` at `.y`), and
//! - `attributeAtVertex(attr, k)` reads for `k = 1` or `2` into companion flat
//!   (`nointerpolation`) inputs named `"VVTXA"` (`k = 1`) and `"VVTXB"` (`k = 2`),
//!   with `index` equal to the source vertex-output register row (`k = 0` uses
//!   the provoking vertex's flat input directly).
//!
//! For any VS + PS triangle pipeline whose pixel shader declares `"VBARY"`,
//! `"VVTXA"` or `"VVTXB"`, [`bary_fallback_gs`] builds a 3-vertex triangle
//! geometry shader that forwards all VS outputs and populates those synthetic
//! inputs per triangle corner.

use super::container::SigElement;
use super::shader::{Geometry, Shader};
use super::bitcode::{Attr, Term, V};
use crate::ShaderError;
use crate::dxbc::{Container, FourCC};

const VERTICES: u32 = 3;
const MAX_SCALARS: u32 = 1024;

/// Returns `Some(dxil)` containing a synthesized triangle pass-through geometry
/// shader if `ps` requires Pascal barycentric / per-vertex fallback inputs
/// (`"VBARY"`, `"VVTXA"`, `"VVTXB"`), or `Ok(None)` if `ps` needs none.
pub fn bary_fallback_gs(vs: &[u8], ps: Option<&[u8]>) -> Result<Option<Vec<u8>>, ShaderError> {
    let Some(ps) = ps else {
        return Ok(None);
    };
    let sig = |dxil: &[u8], fourcc| -> Result<Vec<SigElement>, ShaderError> {
        let c = Container::parse(dxil)?;
        match c.part(fourcc) {
            Some(part) => super::signature(part.data),
            None => Ok(Vec::new()),
        }
    };
    let ps_inputs = sig(ps, FourCC::ISG1)?;
    let needs_bary = ps_inputs
        .iter()
        .any(|e| matches!(e.name.as_str(), "VBARY" | "VVTXA" | "VVTXB"));
    if !needs_bary {
        return Ok(None);
    }
    let vs_outputs = sig(vs, FourCC::OSG1)?;
    build(vs_outputs, &ps_inputs).map(Some)
}

fn build(mut vs_outputs: Vec<SigElement>, ps_inputs: &[SigElement]) -> Result<Vec<u8>, ShaderError> {
    let unsupported = |what| ShaderError::Unsupported { offset: 0, what };
    if vs_outputs.iter().any(|e| e.row.is_none()) {
        return Err(unsupported("a barycentric fallback VS output without a register"));
    }
    for e in &mut vs_outputs {
        e.interp = match (e.kind, e.comp) {
            (3, _) => 4,
            (0 | 6 | 7, 9) => 2,
            (0, _) => 1,
            _ => 0,
        };
        e.usage = (1 << e.cols) - 1;
    }

    let mut s = Shader::new(false);
    s.geometry = Some(Geometry {
        max_vertices: VERTICES,
    });
    s.inputs = vs_outputs.clone();

    let mut gs_outputs = vs_outputs.clone();

    #[derive(Clone, Copy)]
    enum Extra {
        Bary(usize),
        Vertex { out_id: usize, src_row: u32, corner: usize },
        PrimId(usize),
    }
    let mut extras: Vec<Extra> = Vec::new();

    for pe in ps_inputs {
        match pe.name.as_str() {
            "VBARY" => {
                let Some(row) = pe.row else {
                    return Err(unsupported("VBARY without a register row"));
                };
                gs_outputs.push(SigElement {
                    name: "VBARY".into(),
                    index: pe.index,
                    kind: 0,
                    comp: 9,
                    interp: 2,
                    row: Some(row),
                    col: 0,
                    cols: 2,
                    usage: 0b11,
                    half: false,
                });
                extras.push(Extra::Bary(gs_outputs.len() - 1));
            }
            "VVTXA" | "VVTXB" => {
                let Some(row) = pe.row else {
                    return Err(unsupported("VVTX without a register row"));
                };
                let corner = if pe.name == "VVTXA" { 1 } else { 2 };
                gs_outputs.push(SigElement {
                    name: pe.name.clone(),
                    index: pe.index,
                    kind: 0,
                    comp: pe.comp,
                    interp: 1,
                    row: Some(row),
                    col: 0,
                    cols: pe.cols,
                    usage: (1 << pe.cols) - 1,
                    half: false,
                });
                extras.push(Extra::Vertex {
                    out_id: gs_outputs.len() - 1,
                    src_row: pe.index,
                    corner,
                });
            }
            _ => {}
        }
    }

    if let Some(pe) = ps_inputs
        .iter()
        .find(|e| e.kind == 10 && e.row.is_some())
        .filter(|_| !gs_outputs.iter().any(|o| o.kind == 10))
    {
        gs_outputs.push(SigElement {
            interp: 1,
            usage: (1 << pe.cols) - 1,
            ..pe.clone()
        });
        extras.push(Extra::PrimId(gs_outputs.len() - 1));
    }

    let scalars: u32 = gs_outputs.iter().map(|e| u32::from(e.cols)).sum();
    if scalars * VERTICES > MAX_SCALARS {
        return Err(unsupported(
            "barycentric geometry shader exceeds max output scalars",
        ));
    }
    s.outputs = gs_outputs;

    let b = s.entry;
    let mut loaded: Vec<Vec<[V; 3]>> = Vec::with_capacity(s.inputs.len());
    for id in 0..s.inputs.len() {
        let mut cols = Vec::with_capacity(usize::from(s.inputs[id].cols));
        for col in 0..s.inputs[id].cols {
            cols.push([0, 1, 2].map(|vtx| load_in(&mut s, id, col, vtx)));
        }
        loaded.push(cols);
    }

    let prim_id_val = extras
        .iter()
        .any(|e| matches!(e, Extra::PrimId(_)))
        .then(|| s.op(b, "primitiveID.i32", Attr::ReadNone, s.t.i32, 108, &[]));

    let f0 = s.m.f32(0f32.to_bits());
    let f1 = s.m.f32(1f32.to_bits());
    let bary_corners: [[V; 2]; 3] = [[f0, f0], [f1, f0], [f0, f1]];
    let stream = s.m.i8(0);

    for vtx in 0..3usize {
        for (id, cols) in loaded.iter().enumerate() {
            let store_name = if s.outputs[id].comp == 9 {
                "storeOutput.f32"
            } else {
                "storeOutput.i32"
            };
            for (col, vals) in cols.iter().enumerate() {
                let args = [
                    s.m.i32(id as u32),
                    s.m.i32(0),
                    s.m.i8(col as u8),
                    vals[vtx],
                ];
                s.op(b, store_name, Attr::NoUnwind, s.t.void, 5, &args);
            }
        }

        for extra in &extras {
            match *extra {
                Extra::Bary(out_id) => {
                    for ch in 0..2u8 {
                        let args = [
                            s.m.i32(out_id as u32),
                            s.m.i32(0),
                            s.m.i8(ch),
                            bary_corners[vtx][usize::from(ch)],
                        ];
                        s.op(b, "storeOutput.f32", Attr::NoUnwind, s.t.void, 5, &args);
                    }
                }
                Extra::Vertex {
                    out_id,
                    src_row,
                    corner,
                } => {
                    let out_comp = s.outputs[out_id].comp;
                    let out_cols = s.outputs[out_id].cols;
                    let store_name = if out_comp == 9 {
                        "storeOutput.f32"
                    } else {
                        "storeOutput.i32"
                    };
                    for ch in 0..out_cols {
                        let val = find_loaded_channel(&s.inputs, &loaded, src_row, ch, corner)
                            .unwrap_or_else(|| {
                                if out_comp == 9 {
                                    s.m.f32(0)
                                } else {
                                    s.m.i32(0)
                                }
                            });
                        let args = [s.m.i32(out_id as u32), s.m.i32(0), s.m.i8(ch), val];
                        s.op(b, store_name, Attr::NoUnwind, s.t.void, 5, &args);
                    }
                }
                Extra::PrimId(out_id) => {
                    if let Some(pid) = prim_id_val {
                        let args = [s.m.i32(out_id as u32), s.m.i32(0), s.m.i8(0), pid];
                        s.op(b, "storeOutput.i32", Attr::NoUnwind, s.t.void, 5, &args);
                    }
                }
            }
        }
        s.op(b, "emitStream", Attr::NoUnwind, s.t.void, 97, &[stream]);
    }
    s.op(b, "cutStream", Attr::NoUnwind, s.t.void, 98, &[stream]);
    s.m.terminate(b, Term::Ret);
    Ok(s.finish())
}

fn find_loaded_channel(
    inputs: &[SigElement],
    loaded: &[Vec<[V; 3]>],
    row: u32,
    abs_col: u8,
    corner: usize,
) -> Option<V> {
    for (id, e) in inputs.iter().enumerate() {
        if e.row == Some(row) && abs_col >= e.col && abs_col < e.col + e.cols {
            let local_col = usize::from(abs_col - e.col);
            return Some(loaded[id][local_col][corner]);
        }
    }
    None
}

fn load_in(s: &mut Shader, id: usize, col: u8, vertex: u32) -> V {
    let (name, ty) = if s.inputs[id].comp == 9 {
        ("loadInput.f32", s.t.f32)
    } else {
        ("loadInput.i32", s.t.i32)
    };
    let args = [
        s.m.i32(id as u32),
        s.m.i32(0),
        s.m.i8(col),
        s.m.i32(vertex),
    ];
    let entry = s.entry;
    s.op(entry, name, Attr::ReadNone, ty, 4, &args)
}
