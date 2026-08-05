use herdr_balance_panes::{
    balanced_updates, ensure_set_split_ratio_ok, env_pane_id, env_tab_id, layout_export_request,
    layout_set_split_ratio_request, parse_layout_export, resolve_socket_path,
};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let socket_path = resolve_socket_path()?;
    let export = export_layout(&socket_path)?;
    let updates = balanced_updates(&export.root);

    if updates.is_empty() {
        return Ok(());
    }

    for (index, update) in updates.iter().enumerate() {
        let request = layout_set_split_ratio_request(
            &format!("balance:{index}"),
            &export.tab_id,
            &update.path,
            update.ratio,
        );
        let response = request_json(&socket_path, &request)?;
        ensure_set_split_ratio_ok(&response)?;
    }

    Ok(())
}

fn export_layout(socket_path: &Path) -> Result<herdr_balance_panes::LayoutExport, String> {
    // layout.export rejects requests that set both tab_id and pane_id.
    // Prefer the tab from plugin context; fall back to pane, then active tab.
    let tab_id = env_tab_id();
    let pane_id = if tab_id.is_none() {
        env_pane_id()
    } else {
        None
    };
    let request = layout_export_request("balance:export", tab_id.as_deref(), pane_id.as_deref());
    let response = request_json(socket_path, &request)?;
    parse_layout_export(&response)
}

fn request_json(socket_path: &Path, request: &serde_json::Value) -> Result<String, String> {
    let mut stream = UnixStream::connect(socket_path).map_err(|err| {
        format!(
            "failed to connect to Herdr socket {}: {err}",
            socket_path.display()
        )
    })?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();

    let mut payload = serde_json::to_vec(request).map_err(|err| err.to_string())?;
    payload.push(b'\n');
    stream
        .write_all(&payload)
        .map_err(|err| format!("failed to write Herdr request: {err}"))?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|err| format!("failed to read Herdr response: {err}"))?;
    if line.trim().is_empty() {
        return Err("empty response from Herdr socket".into());
    }
    Ok(line)
}
