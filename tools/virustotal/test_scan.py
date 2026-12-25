import io
import json
import urllib.error
from email.message import Message
from itertools import pairwise

import pytest
import scan


class Server:
    """VirusTotal as the script sees it; time moves only when the script sleeps."""

    def __init__(self, engines, known=False, errors=(), stuck=False, report_date=1):
        self.engines, self.known, self.errors = engines, known, list(errors)
        self.stuck, self.report_date, self.sent = stuck, report_date, False
        self.now, self.times, self.calls, self.polls = 0.0, [], [], 0

    def sleep(self, seconds):
        self.now += seconds

    def open(self, request, timeout):
        self.times.append(self.now)
        path = request.full_url.removeprefix(scan.API)
        self.calls.append((request.get_method(), path))
        if self.errors:
            raise urllib.error.HTTPError(request.full_url, self.errors.pop(0), "", Message(), None)
        if path == "/files/upload_url":
            answer = {"data": "https://upload.test/x"}
        elif path in ("https://upload.test/x", "/files"):
            assert b"installer bytes" in request.data
            self.sent = True
            answer = {"data": {"id": "a1"}}
        elif path.endswith("/analyse"):
            self.sent = True
            answer = {"data": {"id": "a1"}}
        elif path.startswith("/analyses/"):
            self.polls += 1
            status = "completed" if self.polls > 1 and not self.stuck else "queued"
            answer = {"data": {"attributes": {"status": status, "results": self.engines}}}
        elif self.known or self.sent:
            date = self.report_date if self.sent else 1
            report = {"last_analysis_date": date, "last_analysis_results": self.engines}
            answer = {"data": {"attributes": report}}
        else:
            raise urllib.error.HTTPError(request.full_url, 404, "", Message(), None)
        return io.BytesIO(json.dumps(answer).encode())


def engines(**verdicts):
    return {"Clean": {"category": "undetected", "result": None}} | {
        name: {"category": category, "result": "Trojan.X"} for name, category in verdicts.items()
    }


def run(tmp_path, monkeypatch, server, *options):
    file = tmp_path / "Ledgera.msi"
    file.write_bytes(b"installer bytes")
    summary = tmp_path / "summary.md"
    monkeypatch.setenv("GITHUB_STEP_SUMMARY", str(summary))
    client = scan.Client("key", server.open, server.sleep, lambda: server.now, lambda: 10**6)
    code = scan.main([*options, str(file)], client)
    return code, summary.read_text()


@pytest.mark.parametrize(
    ("verdicts", "code"),
    [
        ({}, 0),
        ({"Unknown": "malicious"}, 0),
        ({"Microsoft": "malicious"}, 1),
        ({"One": "malicious", "Two": "suspicious"}, 0),
        ({"One": "malicious", "Two": "suspicious", "Three": "malicious"}, 1),
        ({"One": "timeout", "Two": "type-unsupported", "Three": "failure"}, 0),
    ],
)
def test_what_stops_a_release(tmp_path, monkeypatch, verdicts, code):
    assert run(tmp_path, monkeypatch, Server(engines(**verdicts)))[0] == code


def test_report_only_names_the_engine_and_passes(tmp_path, monkeypatch):
    code, summary = run(
        tmp_path, monkeypatch, Server(engines(Microsoft="malicious")), "--report-only"
    )
    assert code == 0
    assert "1 / 2 | Microsoft: Trojan.X" in summary


def test_a_known_file_is_analysed_again_without_uploading(tmp_path, monkeypatch):
    server = Server(engines(), known=True)
    assert run(tmp_path, monkeypatch, server)[0] == 0
    assert server.calls[1][1].endswith("/analyse")
    assert ("GET", "/files/upload_url") not in server.calls


def test_requests_keep_to_the_free_limit(tmp_path, monkeypatch):
    server = Server(engines(), errors=[429])
    assert run(tmp_path, monkeypatch, server)[0] == 0
    assert all(b - a >= 15 for a, b in pairwise(server.times))


@pytest.mark.parametrize("errors", [[401], [503] * 5])
def test_an_unfinished_scan_never_passes(tmp_path, monkeypatch, errors):
    code, summary = run(tmp_path, monkeypatch, Server(engines(), errors=errors), "--report-only")
    assert code == 1
    assert "not scanned" in summary


def test_no_engine_results_never_pass(tmp_path, monkeypatch):
    assert run(tmp_path, monkeypatch, Server({}))[0] == 1


def test_a_missing_key_fails(tmp_path, monkeypatch):
    monkeypatch.delenv("VIRUSTOTAL_API_KEY", raising=False)
    assert scan.main([str(tmp_path / "x")]) == 1


def test_all_files_are_sent_before_waiting_for_any(tmp_path):
    files = [tmp_path / name for name in ("a", "b")]
    for file in files:
        file.write_bytes(b"installer bytes " + file.name.encode())
    server = Server(engines())
    done = scan.Client(
        "key", server.open, server.sleep, lambda: server.now, lambda: 10**6
    ).scan_all(files)
    answers = [done[file] for file in files]
    assert all(isinstance(answer, dict) for answer in answers)
    assert [answer["results"] for answer in answers if isinstance(answer, dict)] == (
        [server.engines] * 2
    )
    paths = [path for _, path in server.calls]
    assert paths.index("/analyses/a1") > max(i for i, p in enumerate(paths) if p == "/files")


def test_a_stuck_analysis_is_answered_by_a_newer_report(tmp_path, monkeypatch):
    server = Server(engines(Microsoft="malicious"), known=True, stuck=True, report_date=2)
    code, summary = run(tmp_path, monkeypatch, server)
    assert code == 1
    assert "Microsoft" in summary


def test_an_old_report_does_not_stand_in_for_a_stuck_analysis(tmp_path, monkeypatch):
    code, summary = run(tmp_path, monkeypatch, Server(engines(), known=True, stuck=True))
    assert code == 1
    assert "did not finish in time" in summary


@pytest.mark.parametrize(("limit", "sent_to"), [(10**6, "/files"), (1, "https://upload.test/x")])
def test_only_a_large_file_gets_an_address_of_its_own(tmp_path, monkeypatch, limit, sent_to):
    monkeypatch.setattr(scan, "DIRECT_UPLOAD_LIMIT", limit)
    server = Server(engines())
    assert run(tmp_path, monkeypatch, server)[0] == 0
    assert [path for method, path in server.calls if method == "POST"] == [sent_to]


@pytest.mark.parametrize(
    ("verdicts", "age", "again"),
    [({}, 3600, False), ({}, 2 * 86400, True), ({"One": "malicious"}, 3600, True)],
)
def test_only_a_new_and_clean_report_is_taken_as_it_is(tmp_path, monkeypatch, verdicts, age, again):
    server = Server(engines(**verdicts), known=True)
    server.sent, server.report_date = True, 10**6 - age
    assert run(tmp_path, monkeypatch, server)[0] == 0
    assert any(path.endswith("/analyse") for _, path in server.calls) == again


@pytest.mark.parametrize(("verdict", "code"), [("undetected", 0), ("malicious", 1)])
def test_an_optional_file_blocks_only_by_a_detection(tmp_path, verdict, code):
    main, extra = tmp_path / "a.msi", tmp_path / "b.exe"
    clean, answer = engines(), engines(Microsoft=verdict)

    class Fake(scan.Client):
        def __init__(self):
            pass

        def scan_all(self, paths):
            extra_scan = {"sha256": "2", "results": answer} if code else scan.ScanError("late")
            return {main: {"sha256": "1", "results": clean}, extra: extra_scan}

    main_first = [str(main), "--optional", str(extra)]
    assert scan.main(main_first, Fake()) == code
