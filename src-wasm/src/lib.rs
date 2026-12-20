mod utils;

use std::collections::HashSet;

use js_sys::{Float64Array, Uint32Array};
use wasm_bindgen::prelude::*;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use roxmltree::Document;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};

const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];
const META_ENTRY: &str = "meta.json";
const BODY_ENTRY: &str = "body.json";
const COMPONENT_DIR: &str = "ComponentsData";

#[derive(Serialize, Deserialize)]
pub struct MdrfMeta {
    pub title: String,
    pub description: String,
    pub tag: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct ParsedArchive {
    meta: MdrfMeta,
    content: String,
    #[serde(rename = "componentData")]
    component_data: HashMap<String, HashMap<String, String>>,
}

fn escape_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn serialize_meta_xml(meta: &MdrfMeta) -> String {
    let tags: String = meta
        .tag
        .iter()
        .map(|tag| format!("<tag>{}</tag>", escape_xml(tag)))
        .collect();
    format!(
        "<meta><title>{}</title><description>{}</description>{}</meta>",
        escape_xml(&meta.title),
        escape_xml(&meta.description),
        tags
    )
}

fn serialize_body_xml(content: &str) -> String {
    format!("<body><content>{}</content></body>", escape_xml(content))
}

fn collect_text(node: roxmltree::Node) -> String {
    let mut out = String::new();
    for child in node.children() {
        if child.is_text() {
            if let Some(text) = child.text() {
                out.push_str(text);
            }
        }
    }
    out
}

fn parse_meta_xml(xml: &str) -> Result<MdrfMeta, String> {
    let doc = Document::parse(xml).map_err(|e| format!("笔记内容不是合法 XML: {}", e))?;
    let root = doc.root_element();
    if root.tag_name().name() != "meta" {
        return Err("meta 根节点名不符".into());
    }
    let mut title = String::new();
    let mut description = String::new();
    let mut tags = Vec::new();
    for child in root.children() {
        if !child.is_element() {
            continue;
        }
        match child.tag_name().name() {
            "title" => title = collect_text(child),
            "description" => description = collect_text(child),
            "tag" => tags.push(collect_text(child)),
            _ => {}
        }
    }
    Ok(MdrfMeta {
        title,
        description,
        tag: tags,
    })
}

fn parse_body_xml(xml: &str) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|e| format!("笔记内容不是合法 XML: {}", e))?;
    let root = doc.root_element();
    if root.tag_name().name() != "body" {
        return Err("body 根节点名不符".into());
    }
    for child in root.children() {
        if child.is_element() && child.tag_name().name() == "content" {
            return Ok(collect_text(child));
        }
    }
    Ok(String::new())
}

fn compress(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())
}

fn decompress(data: &[u8]) -> Result<Vec<u8>, String> {
    // 按 gzip 魔数判断；未压缩的旧归档直接透传
    if data.len() < 2 || data[0] != GZIP_MAGIC[0] || data[1] != GZIP_MAGIC[1] {
        return Ok(data.to_vec());
    }
    let mut decoder = GzDecoder::new(data);
    let mut out = Vec::new();
    decoder.read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

fn build_tar(files: &[(String, Vec<u8>)], mtime: u64) -> Result<Vec<u8>, String> {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, data) in files {
        let mut header = tar::Header::new_ustar();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(mtime);
        header.set_uid(0);
        header.set_gid(0);
        header.set_entry_type(tar::EntryType::Regular);
        // set_path 内部会自动做 USTAR prefix/name 拆分；超长会返回错误
        header
            .set_path(name)
            .map_err(|e| format!("组件数据路径过长，无法写入归档: {}", e))?;
        header.set_cksum();
        builder
            .append(&header, data.as_slice())
            .map_err(|e| e.to_string())?;
    }
    // into_inner 会补齐结束用的两个 512 字节全零块
    builder.into_inner().map_err(|e| e.to_string())
}

fn parse_tar(data: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut archive = tar::Archive::new(data);
    let mut entries = Vec::new();
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry
            .path()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .into_owned();
        let mut content = Vec::new();
        entry.read_to_end(&mut content).map_err(|e| e.to_string())?;
        entries.push((path, content));
    }
    Ok(entries)
}

fn is_safe_path(name: &str) -> bool {
    if name.starts_with('/') || name.starts_with('\\') {
        return false;
    }
    name.split('/')
        .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

#[cfg(target_arch = "wasm32")]
fn current_mtime() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

#[cfg(not(target_arch = "wasm32"))]
fn current_mtime() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[wasm_bindgen(js_name = buildMdrf)]
pub fn build_mdrf(
    meta_json: &str,
    content: &str,
    components_json: &str,
) -> Result<Vec<u8>, JsError> {
    let meta: MdrfMeta =
        serde_json::from_str(meta_json).map_err(|e| JsError::new(&e.to_string()))?;
    let components: HashMap<String, HashMap<String, String>> =
        serde_json::from_str(components_json).map_err(|e| JsError::new(&e.to_string()))?;

    let mut files: Vec<(String, Vec<u8>)> = vec![
        (
            META_ENTRY.to_string(),
            serialize_meta_xml(&meta).into_bytes(),
        ),
        (
            BODY_ENTRY.to_string(),
            serialize_body_xml(content).into_bytes(),
        ),
    ];

    // 排序只为输出确定性；tar 内顺序对解包无影响
    let mut uuids: Vec<_> = components.keys().collect();
    uuids.sort();
    for uuid in uuids {
        let entries = &components[uuid];
        let mut paths: Vec<_> = entries.keys().collect();
        paths.sort();
        for path in paths {
            let data = BASE64
                .decode(&entries[path])
                .map_err(|e| JsError::new(&e.to_string()))?;
            files.push((format!("{}/{}/{}", COMPONENT_DIR, uuid, path), data));
        }
    }

    let tar = build_tar(&files, current_mtime()).map_err(|e| JsError::new(&e))?;
    let gz = compress(&tar).map_err(|e| JsError::new(&e))?;
    Ok(gz)
}

#[wasm_bindgen(js_name = parseMdrf)]
pub fn parse_mdrf(data: &[u8]) -> Result<String, JsError> {
    let tar_bytes = decompress(data).map_err(|e| JsError::new(&e))?;
    let entries = parse_tar(&tar_bytes).map_err(|e| JsError::new(&e))?;

    let mut meta_bytes: Option<Vec<u8>> = None;
    let mut body_bytes: Option<Vec<u8>> = None;
    let mut component_data: HashMap<String, HashMap<String, String>> = HashMap::new();

    for (name, content) in entries {
        if !is_safe_path(&name) {
            continue;
        }
        if name == META_ENTRY && meta_bytes.is_none() {
            meta_bytes = Some(content);
        } else if name == BODY_ENTRY && body_bytes.is_none() {
            body_bytes = Some(content);
        } else if let Some(rest) = name
            .strip_prefix(COMPONENT_DIR)
            .and_then(|r| r.strip_prefix('/'))
        {
            let mut parts = rest.splitn(2, '/');
            if let (Some(uuid), Some(path)) = (parts.next(), parts.next()) {
                component_data
                    .entry(uuid.to_string())
                    .or_default()
                    .insert(path.to_string(), BASE64.encode(&content));
            }
        }
    }

    let meta_bytes = meta_bytes.ok_or_else(|| JsError::new("归档缺少 meta.json 或 body.json"))?;
    let body_bytes = body_bytes.ok_or_else(|| JsError::new("归档缺少 meta.json 或 body.json"))?;

    let meta_xml = std::str::from_utf8(&meta_bytes).map_err(|e| JsError::new(&e.to_string()))?;
    let body_xml = std::str::from_utf8(&body_bytes).map_err(|e| JsError::new(&e.to_string()))?;

    let meta = parse_meta_xml(meta_xml).map_err(|e| JsError::new(&e))?;
    let content = parse_body_xml(body_xml).map_err(|e| JsError::new(&e))?;

    let archive = ParsedArchive {
        meta,
        content,
        component_data,
    };
    serde_json::to_string(&archive).map_err(|e| JsError::new(&e.to_string()))
}

#[derive(Clone, Copy)]
struct Edge {
    coordinate: f64,
    start: f64,
    end: f64,
    index: u32,
    is_end: bool,
}

fn ordered_pair(first: u32, second: u32) -> (u32, u32) {
    if first < second {
        (first, second)
    } else {
        (second, first)
    }
}

fn collect_pairs(edges: &mut [Edge], tolerance: f64, pairs: &mut HashSet<(u32, u32)>) {
    edges.sort_by(|first, second| first.coordinate.total_cmp(&second.coordinate));
    for first_index in 0..edges.len() {
        let first = edges[first_index];
        let mut second_index = first_index + 1;
        while second_index < edges.len() {
            let second = edges[second_index];
            if second.coordinate - first.coordinate > tolerance {
                break;
            }
            if first.index != second.index
                && first.is_end != second.is_end
                && first.start.max(second.start) < first.end.min(second.end)
            {
                pairs.insert(ordered_pair(first.index, second.index));
            }
            second_index += 1;
        }
    }
}

#[wasm_bindgen]
pub fn adjacent_pairs(rectangles: Float64Array, tolerance: f64) -> Result<Uint32Array, JsValue> {
    if !rectangles.length().is_multiple_of(4) {
        return Err(JsValue::from_str("矩形数据长度必须是 4 的倍数"));
    }
    if !tolerance.is_finite() || tolerance < 0.0 {
        return Err(JsValue::from_str("边缘容差必须是非负有限数"));
    }
    let mut values = vec![0.0; rectangles.length() as usize];
    rectangles.copy_to(&mut values);
    if values
        .as_chunks::<4>()
        .0
        .iter()
        .any(|rect| rect.iter().any(|value| !value.is_finite()) || rect[2] < 0.0 || rect[3] < 0.0)
    {
        return Err(JsValue::from_str("矩形坐标必须有限且尺寸非负"));
    }
    let (mut vertical_edges, mut horizontal_edges) = edges_of(&values);
    let mut pairs = HashSet::new();
    collect_pairs(&mut vertical_edges, tolerance, &mut pairs);
    collect_pairs(&mut horizontal_edges, tolerance, &mut pairs);
    let mut pairs = pairs.into_iter().collect::<Vec<_>>();
    pairs.sort_unstable();
    let mut flattened = Vec::with_capacity(pairs.len() * 2);
    for (first, second) in pairs {
        flattened.extend([first, second]);
    }
    let output = Uint32Array::new_with_length(flattened.len() as u32);
    output.copy_from(&flattened);
    Ok(output)
}

#[wasm_bindgen]
pub fn smooth_pressure_stroke(
    points: Float64Array,
    smoothing: f64,
) -> Result<Float64Array, JsValue> {
    if points.length() % 3 != 0 {
        return Err(JsValue::from_str("笔迹数据长度必须是 3 的倍数"));
    }
    if !smoothing.is_finite() || !(0.0..=1.0).contains(&smoothing) {
        return Err(JsValue::from_str("平滑系数必须在 0 到 1 之间"));
    }
    let mut values = vec![0.0; points.length() as usize];
    points.copy_to(&mut values);
    if values
        .chunks_exact(3)
        .any(|point| point.iter().take(3).any(|value| !value.is_finite()))
    {
        return Err(JsValue::from_str("笔迹坐标必须有限"));
    }
    let mut smoothed = values.clone();
    for _ in 0..2 {
        for index in 1..smoothed.len() / 3 - 1 {
            let previous = index * 3 - 3;
            let current = index * 3;
            let next = index * 3 + 3;
            for offset in 0..3 {
                smoothed[current + offset] = smoothed[current + offset] * (1.0 - smoothing)
                    + (smoothed[previous + offset] + smoothed[next + offset]) * smoothing * 0.5;
            }
        }
    }
    Ok(Float64Array::from(smoothed.as_slice()))
}

#[wasm_bindgen]
pub fn transform_annotation_points(
    points: Float64Array,
    origin_x: f64,
    origin_y: f64,
    scale_x: f64,
    scale_y: f64,
    rotation: f64,
    translate_x: f64,
    translate_y: f64,
) -> Result<Float64Array, JsValue> {
    if points.length() % 3 != 0 {
        return Err(JsValue::from_str("笔迹数据长度必须是 3 的倍数"));
    }
    let mut values = vec![0.0; points.length() as usize];
    points.copy_to(&mut values);
    if values.iter().any(|value| !value.is_finite())
        || [
            origin_x,
            origin_y,
            scale_x,
            scale_y,
            rotation,
            translate_x,
            translate_y,
        ]
        .iter()
        .any(|value| !value.is_finite())
    {
        return Err(JsValue::from_str("变换参数必须有限"));
    }
    if scale_x <= 0.0 || scale_y <= 0.0 {
        return Err(JsValue::from_str("缩放比例必须为正数"));
    }
    let cosine = rotation.cos();
    let sine = rotation.sin();
    for point in values.chunks_exact_mut(3) {
        let scaled_x = (point[0] - origin_x) * scale_x;
        let scaled_y = (point[1] - origin_y) * scale_y;
        let x = scaled_x * cosine - scaled_y * sine + origin_x + translate_x;
        let y = scaled_x * sine + scaled_y * cosine + origin_y + translate_y;
        point[0] = x;
        point[1] = y;
    }
    Ok(Float64Array::from(values.as_slice()))
}

fn edges_of(values: &[f64]) -> (Vec<Edge>, Vec<Edge>) {
    let edge_capacity = values.len() / 2;
    let mut vertical = Vec::with_capacity(edge_capacity);
    let mut horizontal = Vec::with_capacity(edge_capacity);
    for (index, rect) in values.chunks_exact(4).enumerate() {
        let [x, y, width, height] = [rect[0], rect[1], rect[2], rect[3]];
        vertical.push(Edge {
            coordinate: x,
            start: y,
            end: y + height,
            index: index as u32,
            is_end: false,
        });
        vertical.push(Edge {
            coordinate: x + width,
            start: y,
            end: y + height,
            index: index as u32,
            is_end: true,
        });
        horizontal.push(Edge {
            coordinate: y,
            start: x,
            end: x + width,
            index: index as u32,
            is_end: false,
        });
        horizontal.push(Edge {
            coordinate: y + height,
            start: x,
            end: x + width,
            index: index as u32,
            is_end: true,
        });
    }
    (vertical, horizontal)
}

#[wasm_bindgen(start)]
pub fn start() {
    utils::set_panic_hook();
}

#[cfg(test)]
mod tests {
    use super::{collect_pairs, edges_of, Edge};
    use std::collections::HashSet;

    #[test]
    fn finds_vertical_and_horizontal_contacts() {
        let rectangles = [
            0.0, 0.0, 10.0, 10.0, 10.0, 2.0, 4.0, 4.0, 2.0, 10.0, 4.0, 3.0,
        ];
        let (mut vertical, mut horizontal) = edges_of(&rectangles);
        let mut pairs = HashSet::new();

        collect_pairs(&mut vertical, 0.0, &mut pairs);
        collect_pairs(&mut horizontal, 0.0, &mut pairs);

        assert_eq!(pairs, HashSet::from([(0, 1), (0, 2)]));
    }

    #[test]
    fn finds_touching_edges_with_overlapping_spans() {
        let mut edges = [
            edge(0.0, 0.0, 10.0, 0, false),
            edge(0.5, 5.0, 15.0, 1, true),
            edge(1.0, 10.0, 20.0, 2, true),
        ];
        let mut pairs = HashSet::new();

        collect_pairs(&mut edges, 1.0, &mut pairs);

        assert_eq!(pairs, HashSet::from([(0, 1)]));
    }

    #[test]
    fn ignores_edges_without_opposing_sides_or_positive_overlap() {
        let mut edges = [
            edge(0.0, 0.0, 10.0, 0, false),
            edge(0.0, 2.0, 8.0, 1, false),
            edge(1.0, 10.0, 20.0, 2, true),
        ];
        let mut pairs = HashSet::new();

        collect_pairs(&mut edges, 1.0, &mut pairs);

        assert!(pairs.is_empty());
    }

    fn edge(coordinate: f64, start: f64, end: f64, index: u32, is_end: bool) -> Edge {
        Edge {
            coordinate,
            start,
            end,
            index,
            is_end,
        }
    }
}
