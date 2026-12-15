//! Manual regression test. The temporary fixtures require just over 2 GiB of free space.
use std::io::{BufWriter, Write};
use std::time::Instant;

use chrono::Utc;
use limita_core::{activity::ActivityReader, Service};

#[test]
#[ignore = "writes a 2 GiB temporary set of JSONL transcripts"]
fn two_gibibytes_of_valid_rollouts() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join(".codex/sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let payload = "x".repeat(256 * 1024);
    let output = format!(r#"{{"type":"response_item","payload":{{"type":"function_call_output","output":"{payload}"}}}}"#);
    for id in 0..8 {
        let path = sessions.join(format!("rollout-{id}.jsonl"));
        let mut file = BufWriter::new(std::fs::File::create(path).unwrap());
        for _ in 0..1024 {
            writeln!(file, "{output}").unwrap();
        }
        let event = r#"{"type":"event_msg","timestamp":"2026-10-16T12:00:00Z","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"output_tokens":10}}}}"#;
        writeln!(file, "{event}\n{event}").unwrap();
        file.flush().unwrap();
    }
    let history = dir.path().join("activity.json");
    let reader = ActivityReader::new(dir.path(), history.clone());
    let scan = || {
        let now = Instant::now();
        let data = reader.read(&[Service::Codex], &Utc);
        assert_eq!(data[&Service::Codex]["2026-10-16"].tokens, 880);
        now.elapsed()
    };
    let first = scan();
    let modified = || history.metadata().unwrap().modified().unwrap();
    let stamp = modified();
    let cached = scan();
    assert_eq!(stamp, modified());
    eprintln!("2 GiB of rollouts, first {first:?}, cached {cached:?}");
}
