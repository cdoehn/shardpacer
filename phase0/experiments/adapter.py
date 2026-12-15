"""Structured Pytest reports from the test process. No test contents in telemetry."""
import json
import hashlib
import os
from pathlib import Path
import time

START = time.monotonic()
SESSION = {}
REPORTS = {}


def pytest_sessionstart(session):
    SESSION["sessionstart"] = time.monotonic()


def pytest_collection_finish(session):
    SESSION["collect_end"] = time.monotonic()
    SESSION["collected"] = [item.nodeid for item in session.items]
    directory = os.environ.get("SP_IDENTITY_DIR")
    if directory:
        rows = {}
        for item in session.items:
            if getattr(item, "originalname", None) == "test_invalid_array_indices_fail_without_mutation":
                token = item.callspec.params["token"]
                rows[item.nodeid] = [item.callspec.indices["token"], hashlib.sha256(token.encode()).hexdigest()]
        if rows:
            worker = getattr(session.config, "workerinput", {}).get("workerid", "local")
            (Path(directory) / ("identity-" + worker + ".json")).write_text(json.dumps(rows))


def pytest_runtest_logreport(report):
    if report.when in {"setup", "call", "teardown"}:
        if hasattr(report, "context"):
            SESSION.setdefault("subtests", {}).setdefault(report.nodeid, []).append(report.outcome)
            return
        REPORTS.setdefault(report.nodeid, {})[report.when] = [report.outcome, report.duration]
        if hasattr(report, "wasxfail"):
            SESSION.setdefault("xfail", {}).setdefault(report.nodeid, {})[report.when] = str(report.wasxfail)


def pytest_sessionfinish(session, exitstatus):
    SESSION["adapter_import"] = START
    SESSION["end"] = time.monotonic()
    SESSION["reports"] = REPORTS
    SESSION["exit"] = int(exitstatus)
    dest = os.environ.get("SP_TRACE")
    if dest and not hasattr(session.config, "workerinput"):
        Path(dest).write_text(json.dumps(SESSION))
