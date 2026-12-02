//! File search through the Windows Search index (the same index the Start menu uses).
//! Windows only; other platforms get no results.

use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::State;

const MAX_HITS: usize = 6;
/// The index returns this many candidates (newest first); Rust then puts names starting with the query on top.
const CANDIDATES: usize = 40;
/// How many past hits are remembered so `open_file` accepts them (slow queries can finish out of order).
const REMEMBER: usize = 60;

#[derive(Clone, Serialize, Deserialize)]
pub struct FileHit {
    #[serde(alias = "Name")]
    pub name: String,
    #[serde(alias = "Path")]
    pub path: String,
    #[serde(default)]
    pub folder: bool,
}

#[derive(Default)]
pub struct Files(Mutex<Vec<FileHit>>);

/// Typed text becomes part of a search query, so drop everything that is a wildcard or control character there.
fn clean(query: &str) -> String {
    query
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '%' | '_' | '[' | ']'))
        .take(64)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Asks the index for files and folders whose name contains `q`, newest first. Costs a few hundred ms (PowerShell start).
fn query_index(q: &str) -> Vec<FileHit> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        // The query travels in an environment variable, never inside the script text.
        let script = format!(
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; \
             $q = $env:WACOS_Q -replace \"'\", \"''\"; \
             $sql = \"SELECT TOP {CANDIDATES} System.ItemName, System.ItemPathDisplay FROM SystemIndex \
             WHERE SCOPE='file:' AND System.ItemName LIKE '%$q%' \
             AND NOT System.ItemPathDisplay LIKE '%\\AppData\\%' \
             AND NOT System.ItemPathDisplay LIKE '%\\node_modules\\%' \
             AND NOT System.ItemPathDisplay LIKE '%\\.git\\%' \
             AND NOT System.ItemPathDisplay LIKE '%\\.rustup\\%' \
             AND NOT System.ItemPathDisplay LIKE '%\\.cargo\\%' \
             AND NOT System.ItemPathDisplay LIKE '%\\.npm\\%' \
             AND NOT System.ItemPathDisplay LIKE '%\\target\\debug\\%' \
             ORDER BY System.DateModified DESC\"; \
             $c = New-Object -ComObject ADODB.Connection; \
             $c.Open(\"Provider=Search.CollatorDSO;Extended Properties='Application=Windows';\"); \
             $r = New-Object -ComObject ADODB.Recordset; $r.Open($sql, $c); \
             $o = @(); \
             while (-not $r.EOF) {{ $o += [pscustomobject]@{{Name=[string]$r.Fields.Item(0).Value; Path=[string]$r.Fields.Item(1).Value}}; $r.MoveNext() }}; \
             $r.Close(); $c.Close(); \
             ConvertTo-Json -Compress -InputObject @($o)"
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .env("WACOS_Q", q)
            .creation_flags(NO_WINDOW)
            .output();
        if let Ok(out) = out {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Ok(mut hits) = serde_json::from_str::<Vec<FileHit>>(text.trim_start_matches('\u{feff}')) {
                hits.retain(|h| !h.name.is_empty() && !h.path.is_empty());
                let lq = q.to_lowercase();
                // Stable sort: names that start with the query first, the index's newest-first order otherwise.
                hits.sort_by_key(|h| !h.name.to_lowercase().starts_with(&lq));
                hits.truncate(MAX_HITS);
                for h in &mut hits {
                    h.folder = std::path::Path::new(&h.path).is_dir();
                }
                return hits;
            }
        }
    }
    let _ = q;
    Vec::new()
}

#[tauri::command]
pub async fn search_files(state: State<'_, Files>, query: String) -> Result<Vec<FileHit>, String> {
    let q = clean(&query);
    if q.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let hits = tauri::async_runtime::spawn_blocking(move || query_index(&q))
        .await
        .map_err(|e| e.to_string())?;
    let mut known = state.0.lock().unwrap();
    known.extend(hits.iter().cloned());
    let extra = known.len().saturating_sub(REMEMBER);
    known.drain(..extra);
    Ok(hits)
}

/// Opens a file or folder with its default app. Only paths we returned from a search are accepted,
/// because the path comes from the webview.
#[tauri::command]
pub fn open_file(state: State<'_, Files>, path: String) -> Result<(), String> {
    if !state.0.lock().unwrap().iter().any(|h| h.path == path) {
        return Err("unknown path".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(&path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        Err("Windows only".into())
    }
}
