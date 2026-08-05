use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Minimum absolute ratio change before we issue a set_split_ratio call.
pub const RATIO_EPSILON: f32 = 1e-4;

/// Herdr clamps split ratios into this range.
pub const MIN_RATIO: f32 = 0.1;
pub const MAX_RATIO: f32 = 0.9;

#[derive(Debug, Clone, PartialEq)]
pub enum LayoutNode {
    Pane,
    Split {
        ratio: f32,
        first: Box<LayoutNode>,
        second: Box<LayoutNode>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct SplitUpdate {
    pub path: Vec<bool>,
    pub ratio: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutExport {
    pub tab_id: String,
    pub root: LayoutNode,
}

#[derive(Debug, Deserialize)]
struct Envelope {
    result: Option<ResultBody>,
    error: Option<ApiError>,
}

#[derive(Debug, Deserialize)]
struct ResultBody {
    #[serde(rename = "type")]
    result_type: String,
    layout: Option<LayoutJson>,
}

#[derive(Debug, Deserialize)]
struct ApiError {
    code: Option<String>,
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LayoutJson {
    tab_id: String,
    root: LayoutNodeJson,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum LayoutNodeJson {
    Pane {},
    Split {
        ratio: f32,
        first: Box<LayoutNodeJson>,
        second: Box<LayoutNodeJson>,
    },
}

impl From<LayoutNodeJson> for LayoutNode {
    fn from(value: LayoutNodeJson) -> Self {
        match value {
            LayoutNodeJson::Pane {} => Self::Pane,
            LayoutNodeJson::Split {
                ratio,
                first,
                second,
            } => Self::Split {
                ratio,
                first: Box::new((*first).into()),
                second: Box::new((*second).into()),
            },
        }
    }
}

pub fn parse_layout_export(json: &str) -> Result<LayoutExport, String> {
    let envelope: Envelope =
        serde_json::from_str(json).map_err(|err| format!("invalid layout.export JSON: {err}"))?;

    if let Some(error) = envelope.error {
        return Err(format!(
            "layout.export failed: {}{}",
            error.code.unwrap_or_else(|| "error".into()),
            error
                .message
                .map(|message| format!(": {message}"))
                .unwrap_or_default()
        ));
    }

    let result = envelope
        .result
        .ok_or_else(|| "layout.export response missing result".to_string())?;
    if result.result_type != "layout_export" {
        return Err(format!(
            "unexpected layout.export result type: {}",
            result.result_type
        ));
    }
    let layout = result
        .layout
        .ok_or_else(|| "layout.export response missing layout".to_string())?;

    Ok(LayoutExport {
        tab_id: layout.tab_id,
        root: layout.root.into(),
    })
}

pub fn count_leaves(node: &LayoutNode) -> usize {
    match node {
        LayoutNode::Pane => 1,
        LayoutNode::Split { first, second, .. } => count_leaves(first) + count_leaves(second),
    }
}

pub fn clamp_ratio(ratio: f32) -> f32 {
    if !ratio.is_finite() {
        return 0.5;
    }
    ratio.clamp(MIN_RATIO, MAX_RATIO)
}

/// Compute split-ratio updates that evenly size panes by leaf weight.
///
/// Same idea as tmux `select-layout -E`: preserve topology, set each split's
/// first-child ratio to `first_leaves / total_leaves`.
pub fn balanced_updates(root: &LayoutNode) -> Vec<SplitUpdate> {
    let mut updates = Vec::new();
    collect_balanced_updates(root, &mut Vec::new(), &mut updates);
    updates
}

fn collect_balanced_updates(
    node: &LayoutNode,
    path: &mut Vec<bool>,
    updates: &mut Vec<SplitUpdate>,
) {
    match node {
        LayoutNode::Pane => {}
        LayoutNode::Split {
            ratio,
            first,
            second,
        } => {
            let first_leaves = count_leaves(first).max(1);
            let second_leaves = count_leaves(second).max(1);
            let total = first_leaves + second_leaves;
            let desired = clamp_ratio(first_leaves as f32 / total as f32);
            if (desired - ratio).abs() > RATIO_EPSILON {
                updates.push(SplitUpdate {
                    path: path.clone(),
                    ratio: desired,
                });
            }

            path.push(false);
            collect_balanced_updates(first, path, updates);
            path.pop();

            path.push(true);
            collect_balanced_updates(second, path, updates);
            path.pop();
        }
    }
}

pub fn layout_export_request(id: &str, tab_id: Option<&str>, pane_id: Option<&str>) -> Value {
    let mut params = serde_json::Map::new();
    if let Some(tab_id) = tab_id.filter(|value| !value.is_empty()) {
        params.insert("tab_id".into(), Value::String(tab_id.to_string()));
    }
    if let Some(pane_id) = pane_id.filter(|value| !value.is_empty()) {
        params.insert("pane_id".into(), Value::String(pane_id.to_string()));
    }
    serde_json::json!({
        "id": id,
        "method": "layout.export",
        "params": Value::Object(params),
    })
}

pub fn layout_set_split_ratio_request(id: &str, tab_id: &str, path: &[bool], ratio: f32) -> Value {
    serde_json::json!({
        "id": id,
        "method": "layout.set_split_ratio",
        "params": {
            "tab_id": tab_id,
            "path": path,
            "ratio": ratio,
        }
    })
}

pub fn ensure_set_split_ratio_ok(json: &str) -> Result<(), String> {
    let value: Value =
        serde_json::from_str(json).map_err(|err| format!("invalid set_split_ratio JSON: {err}"))?;
    if let Some(error) = value.get("error") {
        let code = error.get("code").and_then(Value::as_str).unwrap_or("error");
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default();
        return Err(format!("layout.set_split_ratio failed: {code}: {message}"));
    }
    let result_type = value
        .pointer("/result/type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if result_type != "layout_split_ratio_set" {
        return Err(format!(
            "unexpected layout.set_split_ratio result type: {result_type}"
        ));
    }
    Ok(())
}

pub fn env_tab_id() -> Option<String> {
    std::env::var("HERDR_TAB_ID")
        .ok()
        .filter(|value| !value.is_empty())
}

pub fn env_pane_id() -> Option<String> {
    std::env::var("HERDR_ACTIVE_PANE_ID")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| {
            std::env::var("HERDR_PANE_ID")
                .ok()
                .filter(|value| !value.is_empty())
        })
}

pub fn resolve_socket_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("HERDR_SOCKET_PATH") {
        let path = PathBuf::from(path);
        if path.as_os_str().is_empty() {
            return Err("HERDR_SOCKET_PATH is empty".into());
        }
        return Ok(path);
    }

    let home = std::env::var_os("HOME").ok_or_else(|| "HOME is not set".to_string())?;
    Ok(Path::new(&home).join(".config/herdr/herdr.sock"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane() -> LayoutNode {
        LayoutNode::Pane
    }

    fn split(ratio: f32, first: LayoutNode, second: LayoutNode) -> LayoutNode {
        LayoutNode::Split {
            ratio,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    #[test]
    fn single_pane_needs_no_updates() {
        assert!(balanced_updates(&pane()).is_empty());
    }

    #[test]
    fn two_pane_split_targets_half() {
        let root = split(0.25, pane(), pane());
        assert_eq!(
            balanced_updates(&root),
            vec![SplitUpdate {
                path: vec![],
                ratio: 0.5
            }]
        );
    }

    #[test]
    fn nested_tree_uses_leaf_weights() {
        // H(1 | V(1 | 1)) → root 1/3, inner 1/2
        let root = split(0.7, pane(), split(0.2, pane(), pane()));
        let updates = balanced_updates(&root);
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].path, Vec::<bool>::new());
        assert!((updates[0].ratio - (1.0 / 3.0)).abs() < 1e-5);
        assert_eq!(updates[1].path, vec![true]);
        assert!((updates[1].ratio - 0.5).abs() < 1e-5);
    }

    #[test]
    fn already_balanced_tree_is_noop() {
        let root = split(0.5, pane(), pane());
        assert!(balanced_updates(&root).is_empty());
    }

    #[test]
    fn parses_layout_export_response() {
        let json = r#"{
          "id": "t1",
          "result": {
            "type": "layout_export",
            "layout": {
              "workspace_id": "w1",
              "tab_id": "w1:t1",
              "zoomed": false,
              "focused_pane_id": "w1:p1",
              "root": {
                "type": "split",
                "direction": "right",
                "ratio": 0.3,
                "first": { "type": "pane", "pane_id": "w1:p1" },
                "second": { "type": "pane", "pane_id": "w1:p2" }
              }
            }
          }
        }"#;
        let export = parse_layout_export(json).unwrap();
        assert_eq!(export.tab_id, "w1:t1");
        assert_eq!(count_leaves(&export.root), 2);
        assert_eq!(balanced_updates(&export.root).len(), 1);
    }

    #[test]
    fn parse_layout_export_surfaces_api_errors() {
        let json = r#"{"id":"t1","error":{"code":"layout_not_found","message":"missing"}}"#;
        let err = parse_layout_export(json).unwrap_err();
        assert!(err.contains("layout_not_found"));
    }

    #[test]
    fn set_split_ratio_request_shape() {
        let request = layout_set_split_ratio_request("u1", "w1:t1", &[false, true], 0.4);
        assert_eq!(request["method"], "layout.set_split_ratio");
        assert_eq!(request["params"]["tab_id"], "w1:t1");
        assert_eq!(request["params"]["path"], serde_json::json!([false, true]));
        let ratio = request["params"]["ratio"].as_f64().unwrap();
        assert!((ratio - 0.4).abs() < 1e-5, "ratio was {ratio}");
    }

    #[test]
    fn ensure_set_split_ratio_ok_accepts_success() {
        let json = r#"{"id":"u1","result":{"type":"layout_split_ratio_set","layout":{}}}"#;
        assert!(ensure_set_split_ratio_ok(json).is_ok());
    }

    #[test]
    fn ensure_set_split_ratio_ok_rejects_error() {
        let json = r#"{"id":"u1","error":{"code":"split_not_found","message":"nope"}}"#;
        let err = ensure_set_split_ratio_ok(json).unwrap_err();
        assert!(err.contains("split_not_found"));
    }

    #[test]
    fn clamp_ratio_bounds() {
        assert_eq!(clamp_ratio(0.01), MIN_RATIO);
        assert_eq!(clamp_ratio(0.99), MAX_RATIO);
        assert_eq!(clamp_ratio(f32::NAN), 0.5);
    }
}
