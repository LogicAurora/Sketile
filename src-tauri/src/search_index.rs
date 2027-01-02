use anyhow::{Context, Result, anyhow, bail};
use log::{info, warn};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};
use tauri::Emitter;

use crate::settings_store;
use crate::sketile_note_op::{
    NoteFileLocation, WorkspaceLocation, resolve_note_archive, resolve_skn_file_name,
    resolve_workspace_location,
};
use crate::sketile_note_struct::{SketileFileBody, SketileFileMeta};
use crate::sketile_note_tar::{extract_body, extract_meta, is_skn_compressed};

const DATABASE_FILE_NAME: &str = "search-index.sqlite3";
const SEARCH_PROGRESS_EVENT: &str = "search-index-progress";
const DATABASE_VERSION: i64 = 2;
const VACUUM_PAGE_LIMIT: usize = 128;
const MAX_WORKSPACES: usize = 64;
const MAX_EXTERNAL_FILES: usize = 1000;
const MAX_QUERY_CHARS: usize = 512;
const MAX_BLOCK_TEXT_CHARS: usize = 32_000;
const MAX_SEARCH_SNIPPET_CHARS: usize = 180;
const SEARCH_SNIPPET_CONTEXT_BEFORE: usize = 60;
const DESCRIPTION_LIMIT: usize = 180;
const MAX_RESULTS: usize = 80;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchIndexSyncRequest {
    workspaces: Vec<WorkspaceLocation>,
    external_files: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    query: String,
    limit: Option<usize>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchIndexProgress {
    phase: &'static str,
    completed: usize,
    total: usize,
    current: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchIndexSyncReport {
    indexed: usize,
    skipped: usize,
    failed: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    location: NoteFileLocation,
    note_title: String,
    file_name: String,
    block_uuid: Option<String>,
    component: Option<String>,
    entry_kind: String,
    snippet: String,
    outline_path: Option<String>,
    updated_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteGraph {
    nodes: Vec<NoteGraphNode>,
    edges: Vec<NoteGraphEdge>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteGraphNode {
    id: String,
    file_name: String,
    title: String,
    location: NoteFileLocation,
    updated_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteGraphEdge {
    source: String,
    target: String,
    mention_count: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MentionTarget {
    file_name: Option<String>,
    dir: Option<String>,
    file_path: Option<String>,
}

#[derive(Eq, Hash, PartialEq)]
enum NoteGraphTargetKey {
    Workspace {
        dir: Option<String>,
        file_name: String,
    },
    External(String),
}

struct Candidate {
    archive: PathBuf,
    source_root: String,
    location: NoteFileLocation,
    file_name: String,
}

struct IndexedDocument {
    meta: SketileFileMeta,
    blocks: Vec<IndexedBlock>,
    canvas_links: Vec<(String, String)>,
}

struct IndexedBlock {
    uuid: String,
    component: String,
    text: String,
    outlines: Vec<OutlineEntry>,
    note_links: Vec<(String, String)>,
}

struct OutlineEntry {
    title: String,
    path: String,
    level: usize,
}

struct Heading {
    level: usize,
    title: String,
}

#[tauri::command]
pub async fn sync_search_index(
    app: tauri::AppHandle,
    request: SearchIndexSyncRequest,
) -> std::result::Result<SearchIndexSyncReport, String> {
    let report = tauri::async_runtime::spawn_blocking(move || sync_index(app, request))
        .await
        .map_err(|error| format!("搜索索引任务异常：{error}"))?
        .map_err(|error| format!("{error:#}"))?;
    Ok(report)
}

#[tauri::command]
pub async fn search_notes(request: SearchRequest) -> std::result::Result<Vec<SearchHit>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        search_index(&request.query, request.limit.unwrap_or(MAX_RESULTS))
    })
    .await
    .map_err(|error| format!("搜索任务异常：{error}"))?
    .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
pub async fn get_note_graph() -> std::result::Result<NoteGraph, String> {
    tauri::async_runtime::spawn_blocking(read_note_graph)
        .await
        .map_err(|error| format!("星图查询任务异常：{error}"))?
        .map_err(|error| format!("{error:#}"))
}

fn sync_index(
    app: tauri::AppHandle,
    request: SearchIndexSyncRequest,
) -> Result<SearchIndexSyncReport> {
    validate_sync_request(&request)?;
    emit_progress(&app, "preparing", 0, 0, None);
    let seen_by_root = workspace_roots(&request.workspaces)?;
    let candidates = collect_candidates(request)?;
    let total = candidates.len();
    emit_progress(&app, "indexing", 0, total, None);
    let report = sync_candidates(&app, &candidates, seen_by_root)?;
    emit_progress(&app, "complete", total, total, None);
    info!(
        "搜索索引同步完成：新增或更新 {} 条，跳过 {} 条，失败 {} 条",
        report.indexed,
        report.skipped,
        report.failed.len()
    );
    Ok(report)
}

fn sync_candidates(
    app: &tauri::AppHandle,
    candidates: &[Candidate],
    mut seen_by_root: HashMap<String, HashSet<String>>,
) -> Result<SearchIndexSyncReport> {
    let mut connection = open_index_database()?;
    seen_by_root.insert(String::from("@draft"), HashSet::new());
    let mut report = SearchIndexSyncReport {
        indexed: 0,
        skipped: 0,
        failed: Vec::new(),
    };
    for (index, candidate) in candidates.iter().enumerate() {
        sync_candidate(&mut connection, candidate, &mut report);
        seen_by_root
            .entry(candidate.source_root.clone())
            .or_default()
            .insert(path_key(&candidate.archive));
        emit_progress(
            app,
            "indexing",
            index + 1,
            candidates.len(),
            Some(candidate.file_name.clone()),
        );
    }
    prune_missing_notes(&mut connection, &seen_by_root)?;
    connection.execute_batch(&format!("PRAGMA incremental_vacuum({VACUUM_PAGE_LIMIT});"))?;
    Ok(report)
}

fn sync_candidate(
    connection: &mut Connection,
    candidate: &Candidate,
    report: &mut SearchIndexSyncReport,
) {
    match index_candidate(connection, candidate) {
        Ok(true) => report.indexed += 1,
        Ok(false) => report.skipped += 1,
        Err(error) => {
            warn!("搜索索引笔记失败：{}：{error:#}", candidate.file_name);
            report.failed.push(candidate.file_name.clone());
        }
    }
}

fn workspace_roots(workspaces: &[WorkspaceLocation]) -> Result<HashMap<String, HashSet<String>>> {
    workspaces
        .iter()
        .map(|workspace| {
            let root = resolve_workspace_location(workspace).context("解析搜索工作区")?;
            let root = fs::canonicalize(root).context("规范化搜索工作区")?;
            Ok((format!("workspace:{}", path_key(&root)), HashSet::new()))
        })
        .collect()
}

fn validate_sync_request(request: &SearchIndexSyncRequest) -> Result<()> {
    if request.workspaces.len() > MAX_WORKSPACES {
        bail!("工作区数量超过搜索索引上限");
    }
    if request.external_files.len() > MAX_EXTERNAL_FILES {
        bail!("外部笔记数量超过搜索索引上限");
    }
    if request.external_files.iter().any(|path| path.len() > 4096) {
        bail!("外部笔记路径过长");
    }
    Ok(())
}

fn collect_candidates(request: SearchIndexSyncRequest) -> Result<Vec<Candidate>> {
    let mut candidates = HashMap::new();
    for workspace in request.workspaces {
        collect_workspace_candidates(workspace, &mut candidates)?;
    }
    for file_path in request.external_files {
        collect_external_candidate(file_path, &mut candidates)?;
    }
    collect_draft_candidate(&mut candidates)?;
    let mut candidates: Vec<_> = candidates.into_values().collect();
    candidates.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    Ok(candidates)
}

fn collect_workspace_candidates(
    workspace: WorkspaceLocation,
    candidates: &mut HashMap<String, Candidate>,
) -> Result<()> {
    let root = resolve_workspace_location(&workspace).context("解析搜索工作区")?;
    let root = fs::canonicalize(&root).context("规范化搜索工作区")?;
    let source_root = format!("workspace:{}", path_key(&root));
    for entry in fs::read_dir(&root).context("读取搜索工作区")? {
        let entry = entry.context("读取搜索工作区文件项")?;
        let archive = entry.path();
        if !is_skn_file(&archive) || !archive.is_file() {
            continue;
        }
        insert_workspace_candidate(workspace.clone(), source_root.clone(), archive, candidates)?;
    }
    Ok(())
}

fn insert_workspace_candidate(
    workspace: WorkspaceLocation,
    source_root: String,
    archive: PathBuf,
    candidates: &mut HashMap<String, Candidate>,
) -> Result<()> {
    let archive = fs::canonicalize(&archive).context("规范化笔记路径")?;
    let file_name = file_name_of(&archive)?;
    let location = match resolve_skn_file_name(&file_name) {
        Ok(file_name) => NoteFileLocation::Workspace {
            file_name,
            workspace,
        },
        Err(_) => external_location(&archive, file_name.clone())?,
    };
    candidates.insert(
        path_key(&archive),
        Candidate {
            archive,
            source_root,
            location,
            file_name,
        },
    );
    Ok(())
}

fn collect_external_candidate(
    file_path: String,
    candidates: &mut HashMap<String, Candidate>,
) -> Result<()> {
    let location = NoteFileLocation::ExternalFile {
        file_name: String::new(),
        file_path,
    };
    let resolved = resolve_note_archive(&location).context("校验外部搜索笔记")?;
    let archive = fs::canonicalize(&resolved.archive).context("规范化外部笔记路径")?;
    let file_name = file_name_of(&archive)?;
    insert_external_candidate(archive, file_name, candidates)
}

fn collect_draft_candidate(candidates: &mut HashMap<String, Candidate>) -> Result<()> {
    let location = NoteFileLocation::Draft;
    let resolved = resolve_note_archive(&location).context("解析默认画布路径")?;
    if !resolved.archive.is_file() {
        return Ok(());
    }
    let archive = fs::canonicalize(&resolved.archive).context("规范化默认画布路径")?;
    candidates.insert(
        path_key(&archive),
        Candidate {
            archive,
            source_root: String::from("@draft"),
            location,
            file_name: resolved.note_name,
        },
    );
    Ok(())
}

fn insert_external_candidate(
    archive: PathBuf,
    file_name: String,
    candidates: &mut HashMap<String, Candidate>,
) -> Result<()> {
    let location = external_location(&archive, file_name.clone())?;
    candidates.insert(
        path_key(&archive),
        Candidate {
            source_root: format!("external:{}", path_key(&archive)),
            archive,
            location,
            file_name,
        },
    );
    Ok(())
}

fn external_location(archive: &Path, file_name: String) -> Result<NoteFileLocation> {
    Ok(NoteFileLocation::ExternalFile {
        file_name,
        file_path: archive
            .to_str()
            .ok_or_else(|| anyhow!("笔记路径不是有效 UTF-8"))?
            .to_owned(),
    })
}

fn is_skn_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("skn"))
}

fn file_name_of(path: &Path) -> Result<String> {
    path.file_stem()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("笔记文件名不是有效 UTF-8"))
}

fn index_candidate(connection: &mut Connection, candidate: &Candidate) -> Result<bool> {
    let metadata = fs::metadata(&candidate.archive).context("读取笔记文件属性")?;
    let modified_at = modified_time_millis(&metadata)?;
    let archive_size = metadata.len().min(i64::MAX as u64) as i64;
    if is_current_index(connection, candidate, modified_at, archive_size)? {
        return Ok(false);
    }

    let document = read_indexed_document(&candidate.archive)?;
    write_indexed_document(connection, candidate, document, modified_at, archive_size)?;
    Ok(true)
}

fn modified_time_millis(metadata: &fs::Metadata) -> Result<i64> {
    let duration = metadata
        .modified()
        .context("读取笔记修改时间")?
        .duration_since(UNIX_EPOCH)
        .context("笔记修改时间早于 Unix 纪元")?;
    Ok(duration.as_millis().min(i64::MAX as u128) as i64)
}

fn is_current_index(
    connection: &Connection,
    candidate: &Candidate,
    modified_at: i64,
    archive_size: i64,
) -> Result<bool> {
    let current = connection
        .query_row(
            "SELECT modified_at, archive_size FROM notes WHERE path = ?1",
            [path_key(&candidate.archive)],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()?;
    Ok(current == Some((modified_at, archive_size)))
}

fn read_indexed_document(archive: &Path) -> Result<IndexedDocument> {
    let compressed = is_skn_compressed(archive).context("检测笔记压缩格式")?;
    let meta = read_meta(archive, compressed)?;
    let content = read_body(archive, compressed)?;
    let canvas = parse_canvas(&content)?;
    Ok(build_indexed_document(meta, &canvas))
}

fn read_meta(archive: &Path, compressed: bool) -> Result<SketileFileMeta> {
    let bytes = extract_meta(File::open(archive)?, compressed).context("读取笔记元信息")?;
    let xml = String::from_utf8(bytes).context("笔记元信息不是 UTF-8")?;
    quick_xml::de::from_str(&xml).context("解析笔记元信息")
}

fn read_body(archive: &Path, compressed: bool) -> Result<String> {
    let bytes = extract_body(File::open(archive)?, compressed).context("读取笔记正文")?;
    let xml = String::from_utf8(bytes).context("笔记正文不是 UTF-8")?;
    let body: SketileFileBody = quick_xml::de::from_str(&xml).context("解析笔记正文")?;
    Ok(body.content)
}

fn parse_canvas(content: &str) -> Result<Value> {
    if content.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(content).context("解析画布正文 JSON")
}

fn build_indexed_document(meta: SketileFileMeta, canvas: &Value) -> IndexedDocument {
    let items = canvas
        .get("items")
        .and_then(Value::as_array)
        .or_else(|| canvas.as_array());
    let blocks = items
        .into_iter()
        .flatten()
        .filter_map(parse_indexed_block)
        .collect();
    IndexedDocument {
        meta,
        blocks,
        canvas_links: canvas_links_of(canvas),
    }
}

fn parse_indexed_block(block: &Value) -> Option<IndexedBlock> {
    let uuid = block.get("uuid")?.as_str()?.trim();
    let component = block.get("component")?.as_str()?.trim();
    let config = block.get("config").unwrap_or(&Value::Null);
    if uuid.is_empty() {
        return None;
    }

    let mut text = Vec::new();
    collect_search_text(config, &mut text);
    let label = component_label(component);
    text.push(natural_description(component, config));
    text.insert(0, label.to_owned());
    let text = truncate_text(&text.join(" "));
    let mut headings = Vec::new();
    if component == "RichTextEditor" {
        collect_headings(config.get("content"), &mut Vec::new(), &mut headings);
    }
    let note_links = note_links_of(config);
    Some(IndexedBlock {
        uuid: uuid.to_owned(),
        component: component.to_owned(),
        text,
        outlines: headings,
        note_links,
    })
}

fn component_label(component: &str) -> &'static str {
    match component {
        "RichTextEditor" => "富文本",
        "EditableCodeBlock" => "代码块",
        "MermaidBlock" => "Mermaid 图表",
        "ImageBlock" => "图片",
        "FileBlock" => "附件",
        "LinkBlock" => "链接",
        "TableBlock" => "表格",
        "TaskListBlock" => "任务清单",
        "CanvasTestBench" => "测试台",
        _ => "内容块",
    }
}

fn natural_description(component: &str, config: &Value) -> String {
    let title = component_label(component);
    let content = match component {
        "RichTextEditor" => rich_text_content(config.get("content")),
        "EditableCodeBlock" => format!(
            "{}：{}",
            string_field(config, "language"),
            string_field(config, "code")
        ),
        "MermaidBlock" => nonempty_field(config, "code", "尚未编写图表"),
        "ImageBlock" => image_description(config),
        "FileBlock" => file_description(config),
        "LinkBlock" => link_description(config),
        "TableBlock" => table_description(config),
        "TaskListBlock" => task_description(config),
        "CanvasTestBench" => test_bench_description(config),
        _ => String::new(),
    };
    describe_block_text(title, &content)
}

fn describe_block_text(title: &str, content: &str) -> String {
    let normalized = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let excerpt = normalized
        .chars()
        .take(DESCRIPTION_LIMIT + 1)
        .collect::<String>();
    let content = if excerpt.chars().count() > DESCRIPTION_LIMIT {
        format!(
            "{}…",
            excerpt.chars().take(DESCRIPTION_LIMIT).collect::<String>()
        )
    } else {
        excerpt
    };
    if content.is_empty() {
        title.to_owned()
    } else {
        format!("{title}：{content}")
    }
}

fn rich_text_content(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if let Some(nodes) = value.as_array() {
        return nodes
            .iter()
            .map(|node| rich_text_content(Some(node)))
            .collect::<Vec<_>>()
            .join(" ");
    }
    if value.get("type").and_then(Value::as_str) == Some("text") {
        return value
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
    }
    rich_text_content(value.get("content"))
}

fn string_field(config: &Value, field: &str) -> String {
    config
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn nonempty_field(config: &Value, field: &str, fallback: &str) -> String {
    let value = string_field(config, field);
    if value.is_empty() {
        fallback.to_owned()
    } else {
        value
    }
}

fn image_description(config: &Value) -> String {
    let alt = string_field(config, "alt");
    if !alt.is_empty() {
        return alt;
    }
    let name = string_field(config, "path")
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    nonempty_string(&name, "尚未选择图片")
}

fn file_description(config: &Value) -> String {
    let name = string_field(config, "name");
    if name.is_empty() {
        return String::from("尚未添加文件");
    }
    let mime = string_field(config, "mime");
    let mime = if mime.is_empty() {
        String::new()
    } else {
        format!("，{mime}")
    };
    let size = config
        .get("size")
        .and_then(Value::as_f64)
        .unwrap_or_default();
    format!("{name}{mime}，{}", format_file_size(size))
}

fn format_file_size(bytes: f64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    if !bytes.is_finite() || bytes <= 0.0 {
        return String::from("0 B");
    }
    let exponent = (bytes.log(1024.0).floor() as usize).min(UNITS.len() - 1);
    let value = bytes / 1024_f64.powi(exponent as i32);
    let shown = if exponent == 0 || value >= 10.0 {
        value.round().to_string()
    } else {
        format!("{value:.1}")
    };
    format!("{shown} {}", UNITS[exponent])
}

fn link_description(config: &Value) -> String {
    let title = nonempty_field(config, "siteName", &string_field(config, "title"));
    let parts = [
        title,
        string_field(config, "description"),
        string_field(config, "url"),
    ];
    let content = parts
        .iter()
        .filter(|part| !part.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("。");
    nonempty_string(&content, "尚未设置网址")
}

fn table_description(config: &Value) -> String {
    let rows = config.get("rows").and_then(Value::as_array);
    let rows = rows.map(Vec::as_slice).unwrap_or_default();
    let columns = rows
        .first()
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(2);
    let headers = if config.get("header") == Some(&Value::Bool(false)) {
        String::new()
    } else {
        rows.first()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|cell| !cell.is_empty())
            .collect::<Vec<_>>()
            .join("、")
    };
    let header_text = if headers.is_empty() {
        String::new()
    } else {
        format!("，列名：{headers}")
    };
    format!("{} 行，{columns} 列{header_text}", rows.len())
}

fn task_description(config: &Value) -> String {
    let tasks = config.get("tasks").and_then(Value::as_array);
    let tasks: Vec<_> = tasks
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .collect();
    let completed = tasks
        .iter()
        .filter(|task| task.get("done") == Some(&Value::Bool(true)))
        .count();
    let pending = tasks
        .iter()
        .filter(|task| task.get("done") != Some(&Value::Bool(true)))
        .filter_map(|task| task.get("text").and_then(Value::as_str))
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("、");
    let title = string_field(config, "title");
    let title = if title.is_empty() {
        String::new()
    } else {
        format!("{title}，")
    };
    let pending = if pending.is_empty() {
        String::new()
    } else {
        format!("，待办：{pending}")
    };
    format!(
        "{title}{} 项任务，已完成 {completed} 项{pending}",
        tasks.len()
    )
}

fn test_bench_description(config: &Value) -> String {
    let note = string_field(config, "note");
    let counter = config
        .get("counter")
        .map(ToString::to_string)
        .unwrap_or_else(|| String::from("undefined"));
    let viewport = if is_truthy(config.get("showViewport")) {
        "显示视口信息"
    } else {
        "隐藏视口信息"
    };
    let parts = [note, format!("计数 {counter}"), viewport.to_owned()];
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("，")
}

fn is_truthy(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Null) | None => false,
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(value)) => value.as_f64().is_some_and(|number| number != 0.0),
        Some(Value::String(value)) => !value.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
    }
}

fn nonempty_string(value: &str, fallback: &str) -> String {
    if value.is_empty() {
        fallback.to_owned()
    } else {
        value.to_owned()
    }
}

fn collect_search_text(value: &Value, output: &mut Vec<String>) {
    match value {
        Value::String(text) => append_text(output, text),
        Value::Array(values) => values
            .iter()
            .for_each(|value| collect_search_text(value, output)),
        Value::Object(object) => {
            if object.get("type").and_then(Value::as_str) == Some("mention") {
                append_text(
                    output,
                    object
                        .get("attrs")
                        .and_then(|attrs| attrs.get("label"))
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                );
                return;
            }
            object.iter().for_each(|(key, value)| {
                if !is_private_search_field(key) {
                    collect_search_text(value, output);
                }
            });
        }
        _ => {}
    }
}

fn is_private_search_field(key: &str) -> bool {
    matches!(
        key,
        "uuid" | "id" | "path" | "imageUrl" | "mime" | "type" | "target" | "color"
    )
}

fn append_text(output: &mut Vec<String>, text: &str) {
    let text = text.trim();
    if !text.is_empty() && !text.starts_with("data:") {
        output.push(text.to_owned());
    }
}

fn truncate_text(text: &str) -> String {
    text.chars().take(MAX_BLOCK_TEXT_CHARS).collect()
}

fn collect_headings(
    value: Option<&Value>,
    ancestors: &mut Vec<Heading>,
    output: &mut Vec<OutlineEntry>,
) {
    let Some(value) = value else { return };
    if let Some(array) = value.as_array() {
        array
            .iter()
            .for_each(|child| collect_headings(Some(child), ancestors, output));
        return;
    }
    let Some(object) = value.as_object() else {
        return;
    };
    if object.get("type").and_then(Value::as_str) == Some("heading") {
        append_heading(object, ancestors, output);
    }
    collect_headings(object.get("content"), ancestors, output);
}

fn append_heading(
    object: &serde_json::Map<String, Value>,
    ancestors: &mut Vec<Heading>,
    output: &mut Vec<OutlineEntry>,
) {
    let title = node_text(object.get("content"));
    if title.is_empty() {
        return;
    }
    let level = object
        .get("attrs")
        .and_then(|attrs| attrs.get("level"))
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .clamp(1, 6) as usize;
    while ancestors
        .last()
        .is_some_and(|heading| heading.level >= level)
    {
        ancestors.pop();
    }
    ancestors.push(Heading {
        level,
        title: title.clone(),
    });
    output.push(OutlineEntry {
        title,
        path: heading_path(ancestors),
        level,
    });
}

fn node_text(value: Option<&Value>) -> String {
    let mut text = Vec::new();
    if let Some(value) = value {
        collect_search_text(value, &mut text);
    }
    truncate_text(&text.join(" "))
}

fn heading_path(heading: &[Heading]) -> String {
    heading
        .iter()
        .map(|entry| entry.title.as_str())
        .collect::<Vec<_>>()
        .join(" › ")
}

fn note_links_of(config: &Value) -> Vec<(String, String)> {
    let mut links = Vec::new();
    collect_note_links(config, &mut links);
    links
}

fn collect_note_links(value: &Value, output: &mut Vec<(String, String)>) {
    if let Some(object) = value.as_object() {
        if object.get("type").and_then(Value::as_str) == Some("mention")
            && object
                .get("attrs")
                .and_then(|attrs| attrs.get("kind"))
                .and_then(Value::as_str)
                == Some("note")
        {
            let attrs = &object["attrs"];
            let target = attrs
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let label = attrs
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !target.is_empty() {
                output.push((target.to_owned(), label.to_owned()));
            }
        }
        if let Some(children) = object.get("content") {
            collect_note_links(children, output);
        }
    } else if let Some(array) = value.as_array() {
        array
            .iter()
            .for_each(|child| collect_note_links(child, output));
    }
}

fn canvas_links_of(canvas: &Value) -> Vec<(String, String)> {
    canvas
        .get("links")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|pair| pair.split_once('|'))
        .map(|(left, right)| (left.to_owned(), right.to_owned()))
        .collect()
}

fn write_indexed_document(
    connection: &mut Connection,
    candidate: &Candidate,
    document: IndexedDocument,
    modified_at: i64,
    archive_size: i64,
) -> Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    delete_note_rows(&transaction, &candidate.archive)?;
    write_note_row(
        &transaction,
        candidate,
        &document.meta,
        modified_at,
        archive_size,
    )?;
    write_note_search_entry(&transaction, candidate, &document.meta)?;
    write_block_search_entries(&transaction, candidate, &document)?;
    write_relations(&transaction, candidate, &document)?;
    transaction.commit()?;
    Ok(())
}

fn delete_note_rows(transaction: &Transaction<'_>, archive: &Path) -> Result<()> {
    let archive_path = path_key(archive);
    transaction.execute(
        "DELETE FROM search_fts WHERE note_path = ?1",
        [&archive_path],
    )?;
    transaction.execute(
        "DELETE FROM note_relations WHERE source_path = ?1",
        [&archive_path],
    )?;
    transaction.execute("DELETE FROM notes WHERE path = ?1", [&archive_path])?;
    Ok(())
}

fn write_note_row(
    transaction: &Transaction<'_>,
    candidate: &Candidate,
    meta: &SketileFileMeta,
    modified_at: i64,
    archive_size: i64,
) -> Result<()> {
    let location = serde_json::to_string(&candidate.location).context("编码笔记定位信息")?;
    transaction.execute(
        "INSERT INTO notes(path, source_root, file_name, location, title, description, tags, modified_at, archive_size)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            path_key(&candidate.archive),
            candidate.source_root,
            candidate.file_name,
            location,
            meta.title,
            meta.description,
            meta.tag.join(" "),
            modified_at,
            archive_size,
        ],
    )?;
    Ok(())
}

fn write_note_search_entry(
    transaction: &Transaction<'_>,
    candidate: &Candidate,
    meta: &SketileFileMeta,
) -> Result<()> {
    insert_search_entry(
        transaction,
        &candidate.archive,
        &meta.title,
        &meta.description,
        &meta.tag.join(" "),
        &candidate.file_name,
        "",
        "",
        "",
        "note",
        "",
    )
}

fn write_block_search_entries(
    transaction: &Transaction<'_>,
    candidate: &Candidate,
    document: &IndexedDocument,
) -> Result<()> {
    for block in &document.blocks {
        insert_search_entry(
            transaction,
            &candidate.archive,
            "",
            "",
            "",
            "",
            &block.text,
            &block.uuid,
            &block.component,
            "block",
            "",
        )?;
        write_outline_entries(transaction, candidate, block)?;
    }
    Ok(())
}

fn write_outline_entries(
    transaction: &Transaction<'_>,
    candidate: &Candidate,
    block: &IndexedBlock,
) -> Result<()> {
    for outline in &block.outlines {
        let text = format!("{} 第{}级标题", outline.title, outline.level);
        insert_search_entry(
            transaction,
            &candidate.archive,
            "",
            "",
            "",
            "",
            &text,
            &block.uuid,
            &block.component,
            "outline",
            &outline.path,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn insert_search_entry(
    transaction: &Transaction<'_>,
    archive: &Path,
    title: &str,
    description: &str,
    tags: &str,
    file_name: &str,
    text: &str,
    block_uuid: &str,
    component: &str,
    entry_kind: &str,
    outline_path: &str,
) -> Result<()> {
    transaction.execute(
        "INSERT INTO search_fts(note_title, note_description, tags, file_name, text, outline_path, note_path, block_uuid, component, entry_kind)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            title,
            description,
            tags,
            file_name,
            truncate_text(text),
            outline_path,
            path_key(archive),
            block_uuid,
            component,
            entry_kind,
        ],
    )?;
    Ok(())
}

fn write_relations(
    transaction: &Transaction<'_>,
    candidate: &Candidate,
    document: &IndexedDocument,
) -> Result<()> {
    let source_path = path_key(&candidate.archive);
    for block in &document.blocks {
        write_block_relations(transaction, &source_path, block)?;
    }
    for (left, right) in &document.canvas_links {
        insert_relation(
            transaction,
            &source_path,
            left,
            &format!("block:{right}"),
            "",
        )?;
        insert_relation(
            transaction,
            &source_path,
            right,
            &format!("block:{left}"),
            "",
        )?;
    }
    Ok(())
}

fn write_block_relations(
    transaction: &Transaction<'_>,
    source_path: &str,
    block: &IndexedBlock,
) -> Result<()> {
    for (target, label) in &block.note_links {
        insert_relation(transaction, source_path, &block.uuid, target, label)?;
    }
    Ok(())
}

fn insert_relation(
    transaction: &Transaction<'_>,
    source_path: &str,
    source_block: &str,
    target_ref: &str,
    label: &str,
) -> Result<()> {
    transaction.execute(
        "INSERT OR IGNORE INTO note_relations(source_path, source_block, target_ref, label)
         VALUES (?1, ?2, ?3, ?4)",
        params![source_path, source_block, target_ref, label],
    )?;
    Ok(())
}

fn prune_missing_notes(
    connection: &mut Connection,
    seen_by_root: &HashMap<String, HashSet<String>>,
) -> Result<()> {
    let roots = {
        let mut statement = connection.prepare(
            "SELECT DISTINCT source_root FROM notes
             WHERE source_root LIKE 'workspace:%' OR source_root LIKE 'external:%' OR source_root = '@draft'",
        )?;
        statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for root in roots {
        if !seen_by_root.contains_key(&root) {
            prune_root(connection, &root, &HashSet::new())?;
        }
    }
    for (root, seen) in seen_by_root {
        prune_root(connection, root, seen)?;
    }
    Ok(())
}

fn prune_root(connection: &mut Connection, root: &str, seen: &HashSet<String>) -> Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let stale_paths = {
        let mut statement = transaction.prepare("SELECT path FROM notes WHERE source_root = ?1")?;
        statement
            .query_map([root], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for path in stale_paths {
        if seen.contains(&path) {
            continue;
        }
        transaction.execute("DELETE FROM search_fts WHERE note_path = ?1", [&path])?;
        transaction.execute("DELETE FROM note_relations WHERE source_path = ?1", [&path])?;
        transaction.execute("DELETE FROM notes WHERE path = ?1", [&path])?;
    }
    transaction.commit()?;
    Ok(())
}

fn emit_progress(
    app: &tauri::AppHandle,
    phase: &'static str,
    completed: usize,
    total: usize,
    current: Option<String>,
) {
    let progress = SearchIndexProgress {
        phase,
        completed,
        total,
        current,
    };
    if let Err(error) = app.emit(SEARCH_PROGRESS_EVENT, progress) {
        warn!("发送搜索索引进度失败：{error}");
    }
}

fn open_index_database() -> Result<Connection> {
    let config_dir = settings_store::config_dir().map_err(|error| anyhow!(error))?;
    open_database(&config_dir.join(DATABASE_FILE_NAME))
}

fn open_database(path: &Path) -> Result<Connection> {
    let parent = path.parent().context("搜索索引缺少目录")?;
    fs::create_dir_all(parent).context("创建搜索索引目录")?;
    let connection = Connection::open(path).context("打开搜索索引数据库")?;
    connection
        .busy_timeout(Duration::from_secs(10))
        .context("设置搜索索引等待时间")?;
    initialize_database(&connection)?;
    Ok(connection)
}

fn initialize_database(connection: &Connection) -> Result<()> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > DATABASE_VERSION {
        bail!("搜索索引数据库版本高于当前应用");
    }
    if version > 0 && version < DATABASE_VERSION {
        connection.execute_batch(
            "DROP TABLE IF EXISTS search_fts;
             DROP TABLE IF EXISTS note_relations;
             DROP TABLE IF EXISTS notes;",
        )?;
    }
    connection.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
    connection.execute_batch(
        "PRAGMA journal_mode = WAL;
         CREATE TABLE IF NOT EXISTS notes (
           path TEXT PRIMARY KEY,
           source_root TEXT NOT NULL,
           file_name TEXT NOT NULL,
           location TEXT NOT NULL,
           title TEXT NOT NULL,
           description TEXT NOT NULL,
           tags TEXT NOT NULL,
           modified_at INTEGER NOT NULL,
           archive_size INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS note_relations (
           source_path TEXT NOT NULL,
           source_block TEXT NOT NULL,
           target_ref TEXT NOT NULL,
           label TEXT NOT NULL,
           PRIMARY KEY(source_path, source_block, target_ref)
         );
         CREATE INDEX IF NOT EXISTS note_relations_target
           ON note_relations(target_ref);
         CREATE VIRTUAL TABLE IF NOT EXISTS search_fts USING fts5(
           note_title, note_description, tags, file_name, text, outline_path,
           note_path UNINDEXED, block_uuid UNINDEXED, component UNINDEXED,
           entry_kind UNINDEXED, tokenize = 'trigram'
         );",
    )?;
    connection.pragma_update(None, "user_version", DATABASE_VERSION)?;
    Ok(())
}

fn search_index(query: &str, requested_limit: usize) -> Result<Vec<SearchHit>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    if query.chars().count() > MAX_QUERY_CHARS {
        bail!("搜索词超过长度限制");
    }
    let connection = open_index_database()?;
    search_with_connection(&connection, query, requested_limit)
}

fn read_note_graph() -> Result<NoteGraph> {
    let connection = open_index_database()?;
    build_note_graph(&connection)
}

fn build_note_graph(connection: &Connection) -> Result<NoteGraph> {
    let nodes = read_note_graph_nodes(connection)?;
    let node_id_by_target = nodes
        .iter()
        .filter_map(|node| {
            mention_target_key_from_location(&node.location).map(|key| (key, node.id.clone()))
        })
        .collect::<HashMap<_, _>>();
    let note_ids = nodes
        .iter()
        .map(|node| node.id.as_str())
        .collect::<HashSet<_>>();
    let relations = read_note_graph_relations(connection)?;
    let mut edge_counts = HashMap::<(String, String), usize>::new();
    for (source, target_ref) in relations {
        if !note_ids.contains(source.as_str()) {
            continue;
        }
        let Some(target_key) = mention_target_key_from_ref(&target_ref) else {
            continue;
        };
        let Some(target) = node_id_by_target.get(&target_key) else {
            continue;
        };
        *edge_counts.entry((source, target.clone())).or_default() += 1;
    }
    let mut edges = edge_counts
        .into_iter()
        .map(|((source, target), mention_count)| NoteGraphEdge {
            source,
            target,
            mention_count,
        })
        .collect::<Vec<_>>();
    edges.sort_by(|left, right| (&left.source, &left.target).cmp(&(&right.source, &right.target)));
    Ok(NoteGraph { nodes, edges })
}

fn read_note_graph_nodes(connection: &Connection) -> Result<Vec<NoteGraphNode>> {
    let mut statement = connection.prepare(
        "SELECT path, location, file_name, title, modified_at FROM notes
         ORDER BY title COLLATE NOCASE, path",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, i64>(4)?,
        ))
    })?;
    rows.map(|row| {
        let (id, location_json, file_name, title, updated_at) = row?;
        let location = serde_json::from_str(&location_json)
            .with_context(|| format!("解析星图笔记定位信息：{file_name}"))?;
        Ok(NoteGraphNode {
            id,
            file_name,
            title,
            location,
            updated_at,
        })
    })
    .collect()
}

fn read_note_graph_relations(connection: &Connection) -> Result<Vec<(String, String)>> {
    let mut statement = connection.prepare(
        "SELECT source_path, target_ref FROM note_relations ORDER BY source_path, target_ref",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .context("读取星图提及关系")
}

fn mention_target_key_from_location(location: &NoteFileLocation) -> Option<NoteGraphTargetKey> {
    match location {
        NoteFileLocation::Workspace {
            file_name,
            workspace,
        } => Some(NoteGraphTargetKey::Workspace {
            dir: match workspace {
                WorkspaceLocation::Default => None,
                WorkspaceLocation::Custom { dir } => Some(dir.clone()),
            },
            file_name: file_name.clone(),
        }),
        NoteFileLocation::ExternalFile { file_path, .. } => {
            Some(NoteGraphTargetKey::External(file_path.clone()))
        }
        NoteFileLocation::Draft => None,
    }
}

fn mention_target_key_from_ref(target_ref: &str) -> Option<NoteGraphTargetKey> {
    let target: MentionTarget = serde_json::from_str(target_ref).ok()?;
    if let Some(file_path) = target.file_path.filter(|path| !path.is_empty()) {
        return Some(NoteGraphTargetKey::External(file_path));
    }
    let file_name = target.file_name.filter(|name| !name.is_empty())?;
    Some(NoteGraphTargetKey::Workspace {
        dir: target.dir.filter(|dir| !dir.is_empty()),
        file_name,
    })
}

fn search_with_connection(
    connection: &Connection,
    query: &str,
    requested_limit: usize,
) -> Result<Vec<SearchHit>> {
    let limit = requested_limit.clamp(1, MAX_RESULTS) as i64;
    let mut statement = if query.chars().count() < 3 {
        connection.prepare(SEARCH_LIKE_SQL)?
    } else {
        connection.prepare(SEARCH_MATCH_SQL)?
    };
    let pattern = like_pattern(query);
    let match_query = format!("\"{}\"", query.replace('"', "\"\""));
    let parameter = if query.chars().count() < 3 {
        pattern
    } else {
        match_query
    };
    let is_short_query = query.chars().count() < 3;
    let rows = statement.query_map(params![parameter, limit], |row| {
        let mut hit = map_search_hit(row)?;
        if is_short_query {
            hit.snippet = search_snippet(&hit.snippet, query);
        }
        Ok(hit)
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .context("读取搜索结果")
}

const SEARCH_MATCH_SQL: &str =
    "SELECT n.location, n.title, n.file_name, f.block_uuid, f.component,
            f.entry_kind, f.outline_path,
            CASE f.entry_kind
              WHEN 'note' THEN COALESCE(
                NULLIF(snippet(search_fts, 0, '', '', '…', 16), ''),
                NULLIF(snippet(search_fts, 1, '', '', '…', 16), ''),
                NULLIF(snippet(search_fts, 2, '', '', '…', 16), ''),
                NULLIF(snippet(search_fts, 3, '', '', '…', 16), ''),
                NULLIF(n.description, ''),
                n.title
              )
              WHEN 'outline' THEN COALESCE(NULLIF(snippet(search_fts, 5, '', '', '…', 16), ''), f.outline_path)
              ELSE COALESCE(NULLIF(snippet(search_fts, 4, '', '', '…', 16), ''), f.text)
            END,
            n.modified_at
     FROM search_fts AS f JOIN notes AS n ON n.path = f.note_path
     WHERE search_fts MATCH ?1
     ORDER BY bm25(search_fts), n.modified_at DESC
     LIMIT ?2";

const SEARCH_LIKE_SQL: &str = "SELECT n.location, n.title, n.file_name, f.block_uuid, f.component,
            f.entry_kind, f.outline_path,
            CASE f.entry_kind
              WHEN 'note' THEN CASE
                WHEN n.title LIKE ?1 ESCAPE '\\' THEN n.title
                WHEN n.description LIKE ?1 ESCAPE '\\' THEN n.description
                WHEN n.tags LIKE ?1 ESCAPE '\\' THEN n.tags
                WHEN f.file_name LIKE ?1 ESCAPE '\\' THEN f.file_name
                ELSE n.title
              END
              WHEN 'outline' THEN f.outline_path
              ELSE f.text
            END,
            n.modified_at
     FROM search_fts AS f JOIN notes AS n ON n.path = f.note_path
     WHERE f.note_title LIKE ?1 ESCAPE '\\'
        OR f.note_description LIKE ?1 ESCAPE '\\'
        OR f.tags LIKE ?1 ESCAPE '\\'
        OR f.file_name LIKE ?1 ESCAPE '\\'
        OR f.text LIKE ?1 ESCAPE '\\'
        OR f.outline_path LIKE ?1 ESCAPE '\\'
     ORDER BY n.modified_at DESC
     LIMIT ?2";

fn map_search_hit(row: &rusqlite::Row<'_>) -> rusqlite::Result<SearchHit> {
    let location: String = row.get(0)?;
    let location = serde_json::from_str(&location).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })?;
    let block_uuid: String = row.get(3)?;
    let component: String = row.get(4)?;
    let outline_path: String = row.get(6)?;
    Ok(SearchHit {
        location,
        note_title: row.get(1)?,
        file_name: row.get(2)?,
        block_uuid: nonempty(block_uuid),
        component: nonempty(component),
        entry_kind: row.get(5)?,
        outline_path: nonempty(outline_path),
        snippet: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

fn nonempty(value: String) -> Option<String> {
    (!value.is_empty()).then_some(value)
}

fn like_pattern(query: &str) -> String {
    let escaped = query
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

fn search_snippet(text: &str, query: &str) -> String {
    let char_count = text.chars().count();
    if char_count <= MAX_SEARCH_SNIPPET_CHARS {
        return text.to_owned();
    }

    let match_offset = text
        .to_ascii_lowercase()
        .find(&query.to_ascii_lowercase())
        .unwrap_or(0);
    let match_char = text[..match_offset].chars().count();
    let start = match_char.saturating_sub(SEARCH_SNIPPET_CONTEXT_BEFORE);
    let end = (start + MAX_SEARCH_SNIPPET_CHARS).min(char_count);
    let chars = text.chars().collect::<Vec<_>>();
    let mut snippet = String::new();
    if start > 0 {
        snippet.push('…');
    }
    snippet.extend(chars[start..end].iter());
    if end < char_count {
        snippet.push('…');
    }
    snippet
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_database() -> Result<Connection> {
        let database = Connection::open_in_memory()?;
        initialize_database(&database)?;
        Ok(database)
    }

    fn insert_search_hit(connection: &Connection, text: &str) -> Result<()> {
        let location = serde_json::to_string(&NoteFileLocation::Draft)?;
        connection.execute(
            "INSERT INTO notes(path, source_root, file_name, location, title, description, tags, modified_at, archive_size)
             VALUES ('note', '@draft', 'default', ?1, '测试笔记', '', '', 1, 1)",
            [&location],
        )?;
        connection.execute(
            "INSERT INTO search_fts(note_title, note_description, tags, file_name, text, outline_path,
                                    note_path, block_uuid, component, entry_kind)
             VALUES ('', '', '', '', ?1, '', 'note', 'block', 'RichTextEditor', 'block')",
            [text],
        )?;
        Ok(())
    }

    fn test_candidate() -> Candidate {
        Candidate {
            archive: PathBuf::from("note.skn"),
            source_root: String::from("@draft"),
            location: NoteFileLocation::Draft,
            file_name: String::from("note"),
        }
    }

    fn test_meta() -> SketileFileMeta {
        SketileFileMeta {
            title: String::from("测试笔记"),
            description: String::new(),
            tag: Vec::new(),
        }
    }

    fn insert_graph_note(
        connection: &Connection,
        path: &str,
        file_name: &str,
        title: &str,
        location: NoteFileLocation,
    ) -> Result<()> {
        connection.execute(
            "INSERT INTO notes(path, source_root, file_name, location, title, description, tags, modified_at, archive_size)
             VALUES (?1, 'workspace:/notes', ?2, ?3, ?4, '', '', 1, 1)",
            params![path, file_name, serde_json::to_string(&location)?, title],
        )?;
        Ok(())
    }

    fn task_canvas() -> Value {
        serde_json::json!({
            "items": [{
                "uuid": "task-block",
                "component": "TaskListBlock",
                "config": {
                    "title": "发布计划",
                    "tasks": [
                        { "text": "整理变更", "done": true },
                        { "text": "编写说明", "done": false }
                    ]
                }
            }]
        })
    }

    #[test]
    fn trigram_search_finds_chinese_substrings() -> Result<()> {
        let connection = test_database()?;
        insert_search_hit(&connection, "这是可搜索的自然语言描述")?;

        let hits = search_with_connection(&connection, "搜索的自", MAX_RESULTS)?;

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].block_uuid.as_deref(), Some("block"));
        Ok(())
    }

    #[test]
    fn short_search_finds_chinese_substrings() -> Result<()> {
        let connection = test_database()?;
        insert_search_hit(&connection, "这是可搜索的自然语言描述")?;

        let hits = search_with_connection(&connection, "搜索", MAX_RESULTS)?;

        assert_eq!(hits.len(), 1);
        Ok(())
    }

    #[test]
    fn short_search_returns_context_around_the_match() -> Result<()> {
        let connection = test_database()?;
        let text = format!("{}目标内容", "较早的内容".repeat(300));
        insert_search_hit(&connection, &text)?;

        let hits = search_with_connection(&connection, "目标", MAX_RESULTS)?;

        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.contains("目标"));
        assert!(hits[0].snippet.chars().count() <= MAX_SEARCH_SNIPPET_CHARS + 2);
        Ok(())
    }

    #[test]
    fn short_note_title_search_previews_the_matching_field() -> Result<()> {
        let connection = test_database()?;
        insert_search_hit(&connection, "普通正文")?;
        connection.execute(
            "UPDATE notes SET title = '包含目标的标题', description = '无关描述' WHERE path = 'note'",
            [],
        )?;
        connection.execute(
            "INSERT INTO search_fts(note_title, note_description, tags, file_name, text, outline_path,
                                    note_path, block_uuid, component, entry_kind)
             VALUES ('包含目标的标题', '无关描述', '', '', '', '', 'note', '', '', 'note')",
            [],
        )?;

        let hits = search_with_connection(&connection, "目标", MAX_RESULTS)?;

        let note_hit = hits
            .iter()
            .find(|hit| hit.entry_kind == "note")
            .context("缺少笔记元信息命中")?;
        assert!(note_hit.snippet.contains("目标"));
        assert!(!note_hit.snippet.contains("无关描述"));
        Ok(())
    }

    #[test]
    fn empty_workspace_prunes_removed_notes() -> Result<()> {
        let mut connection = test_database()?;
        insert_search_hit(&connection, "旧笔记内容")?;
        connection.execute("UPDATE notes SET source_root = 'workspace:/notes'", [])?;
        let seen = HashMap::from([(String::from("workspace:/notes"), HashSet::new())]);

        prune_missing_notes(&mut connection, &seen)?;

        let count: i64 =
            connection.query_row("SELECT count(*) FROM search_fts", [], |row| row.get(0))?;
        assert_eq!(count, 0);
        Ok(())
    }

    #[test]
    fn removed_external_note_is_pruned() -> Result<()> {
        let mut connection = test_database()?;
        insert_search_hit(&connection, "旧外部笔记")?;
        connection.execute(
            "UPDATE notes SET source_root = 'external:/notes/old.skn'",
            [],
        )?;

        prune_missing_notes(&mut connection, &HashMap::new())?;

        let count: i64 =
            connection.query_row("SELECT count(*) FROM notes", [], |row| row.get(0))?;
        assert_eq!(count, 0);
        Ok(())
    }

    #[test]
    fn note_graph_resolves_mentions_and_counts_linked_blocks() -> Result<()> {
        let connection = test_database()?;
        insert_graph_note(
            &connection,
            "/notes/source.skn",
            "source",
            "来源",
            NoteFileLocation::Workspace {
                file_name: String::from("source"),
                workspace: WorkspaceLocation::Default,
            },
        )?;
        insert_graph_note(
            &connection,
            "/notes/target.skn",
            "target",
            "目标",
            NoteFileLocation::Workspace {
                file_name: String::from("target"),
                workspace: WorkspaceLocation::Default,
            },
        )?;
        let target_ref = serde_json::json!({"fileName": "target"}).to_string();
        for block in ["block-1", "block-2"] {
            connection.execute(
                "INSERT INTO note_relations(source_path, source_block, target_ref, label)
                 VALUES ('/notes/source.skn', ?1, ?2, '目标')",
                params![block, target_ref],
            )?;
        }

        let graph = build_note_graph(&connection)?;

        assert_eq!(graph.nodes.len(), 2);
        assert_eq!(graph.edges.len(), 1);
        assert_eq!(graph.edges[0].source, "/notes/source.skn");
        assert_eq!(graph.edges[0].target, "/notes/target.skn");
        assert_eq!(graph.edges[0].mention_count, 2);
        Ok(())
    }

    #[test]
    fn outline_search_returns_its_block_and_path() -> Result<()> {
        let mut connection = test_database()?;
        let meta = SketileFileMeta {
            title: String::from("测试笔记"),
            description: String::new(),
            tag: Vec::new(),
        };
        let canvas = serde_json::json!({
            "items": [{
                "uuid": "block",
                "component": "RichTextEditor",
                "config": { "content": { "type": "doc", "content": [
                    { "type": "heading", "attrs": { "level": 1 }, "content": [
                        { "type": "text", "text": "项目" }
                    ] },
                    { "type": "heading", "attrs": { "level": 2 }, "content": [
                        { "type": "text", "text": "计划" }
                    ] }
                ] } }
            }]
        });
        let candidate = Candidate {
            archive: PathBuf::from("note.skn"),
            source_root: String::from("@draft"),
            location: NoteFileLocation::Draft,
            file_name: String::from("note"),
        };
        let document = build_indexed_document(meta, &canvas);

        write_indexed_document(&mut connection, &candidate, document, 1, 1)?;
        let hits = search_with_connection(&connection, "项目 › 计划", MAX_RESULTS)?;

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].entry_kind, "outline");
        assert_eq!(hits[0].block_uuid.as_deref(), Some("block"));
        assert_eq!(hits[0].outline_path.as_deref(), Some("项目 › 计划"));
        Ok(())
    }

    #[test]
    fn note_title_search_returns_a_nonempty_snippet() -> Result<()> {
        let connection = test_database()?;
        insert_search_hit(&connection, "正文")?;
        connection.execute(
            "INSERT INTO search_fts(note_title, note_description, tags, file_name, text, outline_path,
                                    note_path, block_uuid, component, entry_kind)
             VALUES ('搜索标题匹配', '', '', '', '', '', 'note', '', '', 'note')",
            [],
        )?;

        let hits = search_with_connection(&connection, "标题匹配", MAX_RESULTS)?;

        assert_eq!(hits[0].entry_kind, "note");
        assert!(hits[0].snippet.contains("标题匹配"));
        Ok(())
    }

    #[test]
    fn dynamic_description_is_searchable() -> Result<()> {
        let mut connection = test_database()?;
        let document = build_indexed_document(test_meta(), &task_canvas());
        let candidate = test_candidate();
        write_indexed_document(&mut connection, &candidate, document, 1, 1)?;

        let hits = search_with_connection(&connection, "已完成 1 项", MAX_RESULTS)?;

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].block_uuid.as_deref(), Some("task-block"));
        Ok(())
    }
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
