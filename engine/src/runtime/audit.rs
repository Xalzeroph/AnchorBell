use std::{
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use super::control_plane::HealthTransition;

pub const RUNTIME_AUDIT_SCHEMA_VERSION: u16 = 1;

#[derive(Debug, Serialize)]
pub struct RuntimeAuditEvent {
    pub schema_version: u16,
    pub sequence: u64,
    pub event: &'static str,
    pub recorded_at_ms: u64,
    pub transition: HealthTransition,
}

#[derive(Debug)]
struct AuditFileLock {
    path: PathBuf,
}

impl AuditFileLock {
    async fn acquire(path: &Path) -> io::Result<Self> {
        let lock_path = PathBuf::from(format!("{}.lock", path.display()));
        for _ in 0..200 {
            match tokio::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
                .await
            {
                Ok(_) => return Ok(Self { path: lock_path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    if let Ok(metadata) = tokio::fs::metadata(&lock_path).await {
                        if metadata
                            .modified()
                            .ok()
                            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
                            .is_some_and(|age| age > Duration::from_secs(60))
                        {
                            let _ = tokio::fs::remove_file(&lock_path).await;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "timed out acquiring runtime audit lock",
        ))
    }
}

impl Drop for AuditFileLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[derive(Debug)]
pub struct AuditSink {
    path: PathBuf,
    next_sequence: u64,
}

fn next_sequence_from_line(line: &[u8]) -> io::Result<u64> {
    let sequence = serde_json::from_slice::<serde_json::Value>(line)
        .ok()
        .and_then(|value| value.get("sequence")?.as_u64())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid audit tail"))?;
    sequence
        .checked_add(1)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "audit sequence exhausted"))
}

#[cfg(test)]
fn next_sequence_from_body(body: &str) -> io::Result<u64> {
    body.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map_or(Ok(0), |line| next_sequence_from_line(line.as_bytes()))
}

async fn persisted_next_sequence(path: &Path) -> io::Result<u64> {
    let mut file = match tokio::fs::File::open(path).await {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut remaining = file.seek(io::SeekFrom::End(0)).await?;
    let mut buffer = [0u8; 8192];
    let mut tail = Vec::new();
    let mut has_content = false;
    while remaining != 0 {
        let count = remaining.min(buffer.len() as u64) as usize;
        remaining -= count as u64;
        file.seek(io::SeekFrom::Start(remaining)).await?;
        file.read_exact(&mut buffer[..count]).await?;
        for &byte in buffer[..count].iter().rev() {
            if byte == b'\n' {
                if has_content {
                    tail.reverse();
                    return next_sequence_from_line(&tail);
                }
                tail.clear();
            } else {
                has_content |= !byte.is_ascii_whitespace();
                tail.push(byte);
            }
        }
    }
    if has_content {
        tail.reverse();
        next_sequence_from_line(&tail)
    } else {
        Ok(0)
    }
}

impl AuditSink {
    pub fn from_environment(default_path: impl Into<PathBuf>) -> Self {
        let path = std::env::var_os("ANCHORBELL_AUDIT_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| default_path.into());
        Self {
            path,
            next_sequence: 0,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub async fn append_health_transition(
        &mut self,
        transition: HealthTransition,
        recorded_at_ms: u64,
    ) -> Result<(), io::Error> {
        if transition.system_id.trim().is_empty()
            || transition.observed_at_ms == 0
            || recorded_at_ms < transition.observed_at_ms
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "runtime audit transition has invalid identity or timestamps",
            ));
        }
        if let Some(parent) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            tokio::fs::create_dir_all(parent).await?;
        }
        let _lock = AuditFileLock::acquire(&self.path).await?;
        self.next_sequence = self.next_sequence.max(persisted_next_sequence(&self.path).await?);
        if self.next_sequence == u64::MAX {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "audit sequence exhausted",
            ));
        }
        let event = RuntimeAuditEvent {
            schema_version: RUNTIME_AUDIT_SCHEMA_VERSION,
            sequence: self.next_sequence,
            event: "system_health_transition",
            recorded_at_ms,
            transition,
        };
        let mut bytes =
            serde_json::to_vec(&event).map_err(|error| io::Error::other(error.to_string()))?;
        bytes.push(b'\n');
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .await?;
        file.write_all(&bytes).await?;
        file.flush().await?;
        self.next_sequence += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::SystemState;
    #[tokio::test]
    async fn audit_sink_writes_versioned_transition() {
        let path = std::env::temp_dir().join(format!(
            "anchorbell-runtime-audit-{}.jsonl",
            std::process::id()
        ));
        let mut sink = AuditSink::from_environment(path.clone());
        sink.append_health_transition(
            HealthTransition {
                system_id: "control.kernel".to_owned(),
                from: SystemState::Discovered,
                to: SystemState::Ready,
                stale: false,
                observed_at_ms: 10,
                diagnostics: Vec::new(),
            },
            11,
        )
        .await
        .unwrap();
        let mut restarted = AuditSink::from_environment(path.clone());
        restarted
            .append_health_transition(
                HealthTransition {
                    system_id: "control.kernel".to_owned(),
                    from: SystemState::Ready,
                    to: SystemState::Halted,
                    stale: false,
                    observed_at_ms: 12,
                    diagnostics: vec!["test".to_owned()],
                },
                13,
            )
            .await
            .unwrap();
        let body = tokio::fs::read_to_string(&path).await.unwrap();
        assert!(body.contains(r#""schema_version":1"#));
        assert!(body.contains(r#""system_id":"control.kernel""#));
        let sequences = body
            .lines()
            .map(|line| {
                serde_json::from_str::<serde_json::Value>(line).unwrap()["sequence"]
                    .as_u64()
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(sequences, vec![0, 1]);
        let _ = tokio::fs::remove_file(path).await;
    }

    #[tokio::test]
    async fn audit_sink_rejects_future_or_unidentified_transitions() {
        let path = std::env::temp_dir().join(format!(
            "anchorbell-runtime-audit-invalid-{}.jsonl",
            std::process::id()
        ));
        let mut sink = AuditSink::from_environment(path.clone());
        let invalid = HealthTransition {
            system_id: "  ".to_owned(),
            from: SystemState::Discovered,
            to: SystemState::Ready,
            stale: false,
            observed_at_ms: 20,
            diagnostics: Vec::new(),
        };
        let error = sink
            .append_health_transition(invalid, 10)
            .await
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(!path.exists());
    }

    #[test]
    fn audit_tail_corruption_or_exhaustion_fails_closed() {
        assert_eq!(next_sequence_from_body("").unwrap(), 0);
        assert_eq!(next_sequence_from_body(r#"{"sequence":41}"#).unwrap(), 42);
        assert_eq!(
            next_sequence_from_body("{not-json").unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            next_sequence_from_body(&format!(r#"{{"sequence":{}}}"#, u64::MAX))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }
}
