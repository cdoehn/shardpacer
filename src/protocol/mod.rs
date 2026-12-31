use crate::domain::*;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Status,
    Config {
        key: Option<String>,
        value: Option<String>,
    },
    Inquire(crate::flow::Inquiry),
    Stop,
    RequestStart(Start),
    CalibrationRun(crate::calibration::Inputs),
    CalibrationShow {
        calibration_id: String,
    },
    CalibrationList,
    CalibrationCancel {
        calibration_id: String,
    },
    RunnerAdd(crate::runner::Registration),
    RunnerShow {
        host: HostId,
    },
    RunnerList,
    TimingList {
        source: String,
        test: Option<String>,
        runner: Option<HostId>,
    },
    TimingRemeasure {
        source: String,
        test: TestId,
        runner: HostId,
        worker: Option<String>,
        environment: String,
    },
    RunnerPerformance {
        host: HostId,
        worker: Option<String>,
        class: Option<String>,
    },
    RunnerSlots {
        host: HostId,
        slots: u32,
    },
    RunnerRemove {
        host: HostId,
    },
    RunnerPreflight {
        host: HostId,
        query: crate::runner::preflight::Query,
    },
    RunnerCheck {
        host: HostId,
    },
    RunnerStart {
        grant: Box<Start>,
        job: crate::runner::Job,
    },
    RunnerAbort {
        attempt_id: AttemptId,
        reason: String,
    },
    RunnerReconcile {
        attempt_id: AttemptId,
    },
    Result(Finish),
    Clean {
        scope: crate::clean::Scope,
        apply: bool,
        request_id: Option<String>,
    },
    CleanStatus {
        id: String,
    },
    BatchList {
        source: Option<String>,
    },
    BatchCancel {
        batch_id: BatchId,
    },
    BatchResults {
        batch_id: BatchId,
        test: Option<String>,
    },
    AttemptLogs {
        attempt_id: AttemptId,
    },
    RunnerConfig {
        host: HostId,
        key: Option<String>,
        value: Option<String>,
    },
    BatchBegin(crate::batch::Submission),
    BatchChunk {
        #[serde(default)]
        requested: Vec<String>,
        #[serde(default)]
        resolved: Vec<String>,
    },
    BatchEnd {
        resolved_snapshot: SnapshotId,
    },
    CollectionError {
        collection_id: String,
        snapshot: SnapshotId,
        origin: String,
        diagnosis: String,
    },
    BatchRerunFailed {
        batch_id: BatchId,
        repo: std::path::PathBuf,
        request_id: Option<String>,
    },
    BatchDiagnose {
        batch_id: BatchId,
    },
    BatchAttempts {
        batch_id: BatchId,
        test: Option<String>,
    },
    BatchTests {
        batch_id: BatchId,
    },
    BatchWait {
        batch_id: BatchId,
    },
    BatchProfile {
        name: String,
    },
    BatchSaveProfile {
        batch_id: BatchId,
        name: String,
    },
    BatchShow {
        batch_id: BatchId,
    },
    QueueFocus,
    BatchSetPriority {
        batch_id: BatchId,
        priority: i64,
    },
    Eligibility {
        batch_id: BatchId,
        generation: u64,
    },
    AttemptArtifacts {
        attempt_id: AttemptId,
    },
    AttemptShow {
        attempt_id: AttemptId,
    },
    OptionalArtifact {
        key: AttemptKey,
        name: String,
        object: Artifact,
    },
    ArtifactUpload(Artifact),
    ArtifactGet {
        sha256: String,
    },
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply {
    Cleanup(crate::clean::Report),
    BatchList {
        batches: Vec<crate::inspection::BatchSummary>,
    },
    Results {
        batch_id: BatchId,
        results: Vec<crate::inspection::TestResult>,
        #[serde(default)]
        totals: crate::domain::OutcomeTotals,
    },
    CleanedDetails {
        key: AttemptKey,
    },
    Logs {
        key: AttemptKey,
        logs: std::collections::BTreeMap<String, Artifact>,
    },
    CalibrationStarted {
        calibration_id: String,
    },
    Calibration {
        run: crate::calibration::Report,
    },
    Calibrations {
        runs: Vec<crate::calibration::Report>,
    },
    Settings {
        values: std::collections::BTreeMap<String, u64>,
    },
    Status {
        running: bool,
    },
    Stopped,
    Listed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diagnosis: Option<String>,
        #[serde(default)]
        timing: crate::monitor::InvocationTiming,
        selectors: Vec<String>,
    },
    Runner(crate::runner::HostStatus),
    Preflight {
        host: HostId,
        report: crate::runner::preflight::Report,
    },
    Timings {
        entries: Vec<crate::learning::history::Timing>,
    },
    Remeasurement(crate::learning::history::MeasurementRequest),
    Performance {
        host: HostId,
        worker: Option<String>,
        profile: Option<String>,
    },
    Runners {
        hosts: Vec<crate::runner::HostStatus>,
    },
    RunnerAttempt {
        response: crate::runner::AgentReply,
    },
    BatchProfile {
        profile: crate::batch::SavedProfile,
    },
    Accepted {
        batch_id: BatchId,
    },
    Batch {
        batch: Box<crate::batch::Batch>,
    },
    Focus(crate::batch::Focus),
    RerunPreview {
        preview: crate::batch::RerunPreview,
    },
    Diagnosis {
        report: Box<crate::inspection::diagnosis::Report>,
    },
    Attempts {
        batch_id: BatchId,
        attempts: Vec<crate::history::AttemptSummary>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        infrastructure_failures: Vec<crate::history::FailureGroup>,
    },
    Tests {
        batch_id: BatchId,
        tests: Vec<crate::failfast::TestState>,
        #[serde(default)]
        totals: crate::domain::OutcomeTotals,
    },
    BatchFinished {
        batch_id: BatchId,
        exit_code: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diagnosis: Option<String>,
    },
    PrioritySet {
        batch_id: BatchId,
        batch_priority: i64,
        focus: crate::batch::Focus,
    },
    Eligibility(crate::batch::Eligibility),
    CollectionFailed {
        #[serde(default)]
        timing: crate::monitor::InvocationTiming,
        code: i32,
        collection_id: String,
        snapshot: SnapshotId,
        origin: String,
        diagnosis: String,
    },
    Start(Box<Start>),
    Ack(Ack),
    Artifacts {
        key: crate::domain::AttemptKey,
        artifacts: std::collections::BTreeMap<String, crate::domain::Artifact>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pending_optional: Vec<String>,
    },
    Attempt {
        record: Box<crate::store::AttemptRecord>,
    },
    ArtifactStored(Artifact),
    ArtifactData(Artifact),
    Error {
        code: i32,
        message: String,
    },
}
impl From<Error> for Reply {
    fn from(e: Error) -> Self {
        Self::Error {
            code: e.code(),
            message: e.to_string(),
        }
    }
}
pub fn read<T: serde::de::DeserializeOwned>(reader: &mut impl BufRead) -> Result<Option<T>> {
    let mut line = Vec::new();
    if reader.read_until(b'\n', &mut line)? == 0 || line.last() != Some(&b'\n') {
        return Ok(None);
    }
    let value: serde_json::Value = serde_json::from_slice(&line)?;
    if value.get("version").and_then(|v| v.as_u64()) != Some(1) {
        return Err(Error::Invalid("unsupported protocol version".into()));
    }
    Ok(Some(serde_json::from_value(value)?))
}
#[derive(Serialize)]
struct Frame<'a, T> {
    version: u8,
    #[serde(flatten)]
    body: &'a T,
}
pub fn write<T: Serialize>(writer: &mut impl Write, body: &T) -> Result<()> {
    let mut line = serde_json::to_vec(&Frame { version: 1, body })?;
    line.push(b'\n');
    writer.write_all(&line)?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    struct CountWrites {
        bytes: Vec<u8>,
        calls: usize,
        max_chunk: usize,
    }
    impl CountWrites {
        fn new(max_chunk: usize) -> Self {
            Self {
                bytes: Vec::new(),
                calls: 0,
                max_chunk,
            }
        }
    }
    impl Write for CountWrites {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            let count = self.max_chunk.min(data.len());
            self.bytes.extend_from_slice(&data[..count]);
            self.calls += 1;
            Ok(count)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn buffered_control_frame_preserves_wire_bytes_and_coalesces_writes() {
        let request = Request::CleanStatus {
            id: "job-01".into(),
        };
        let mut streamed = CountWrites::new(usize::MAX);
        serde_json::to_writer(
            &mut streamed,
            &Frame {
                version: 1,
                body: &request,
            },
        )
        .unwrap();
        streamed.write_all(b"\n").unwrap();
        let mut buffered = CountWrites::new(usize::MAX);
        write(&mut buffered, &request).unwrap();
        assert_eq!(streamed.bytes, buffered.bytes);
        assert!(streamed.calls > buffered.calls);
        assert_eq!(buffered.calls, 1);
        eprintln!(
            "control_frame_bytes={} streamed_writes={} buffered_writes={}",
            buffered.bytes.len(),
            streamed.calls,
            buffered.calls
        );
        let mut partial = CountWrites::new(3);
        write(&mut partial, &request).unwrap();
        assert_eq!(partial.bytes, streamed.bytes);
        assert!(
            matches!(read::<Request>(&mut partial.bytes.as_slice()).unwrap(), Some(Request::CleanStatus { id }) if id=="job-01")
        );
    }
}
