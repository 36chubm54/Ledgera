"""Scan files with VirusTotal and decide whether a release may go out.

    VIRUSTOTAL_API_KEY=... python scan.py [--report-only] FILE...

Stops the release (exit code 1) when Microsoft or at least three engines flag a file; fewer
are only a warning. A scan that could not be finished also fails: run the job again. For a
file given with --optional it is only a warning; a detection there still counts.
The free API key allows 4 requests a minute, so requests are spaced out.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
import time
import urllib.error
import urllib.request
import uuid
from pathlib import Path

API = "https://www.virustotal.com/api/v3"
REPORT = "https://www.virustotal.com/gui/file/"
REQUEST_GAP = 16.0
POLL_GAP = 45.0
# Larger files need an address of their own; smaller ones go straight to /files.
DIRECT_UPLOAD_LIMIT = 32_000_000
# A clean report this new is taken as it is: analysing a file again can take over 45 minutes.
FRESH = 24 * 3600
SCAN_LIMIT = 45 * 60.0
# An analysis can stay "queued" for good while the file's own report already has the answers.
REPORT_AFTER = 10 * 60.0
# Two machine-learning engines flag the unsigned update helper. Back to 2 once releases are signed.
BLOCKING_COUNT = 3
BLOCKING_ENGINE = "Microsoft"
FLAGGED = ("malicious", "suspicious")


class ScanError(Exception):
    pass


class Client:
    def __init__(
        self,
        key: str,
        opener=urllib.request.urlopen,
        sleep=time.sleep,
        clock=time.monotonic,
        now=time.time,
    ):
        self._key = key
        self._open = opener
        self._sleep = sleep
        self._clock = clock
        self._now = now
        self._last: float | None = None

    def _request(
        self, method: str, url: str, body: bytes | None = None, content_type: str | None = None
    ):
        """The JSON answer, or None for 404."""
        reason = ""
        for attempt in range(5):
            if self._last is not None:
                self._sleep(max(0.0, self._last + REQUEST_GAP - self._clock()))
            request = urllib.request.Request(url, data=body, method=method)
            request.add_header("x-apikey", self._key)
            request.add_header("accept", "application/json")
            if content_type:
                request.add_header("content-type", content_type)
            try:
                with self._open(request, timeout=600) as response:
                    return json.load(response)
            except urllib.error.HTTPError as error:
                if error.code == 404:
                    return None
                if error.code in (401, 403):
                    raise ScanError("VirusTotal refused the API key") from error
                if error.code != 429 and error.code < 500:
                    raise ScanError(f"VirusTotal answered {error.code}") from error
                reason = f"VirusTotal answered {error.code}"
            except (OSError, ValueError) as error:
                reason = f"VirusTotal could not be reached ({type(error).__name__})"
            finally:
                self._last = self._clock()
            print(f"{reason}, attempt {attempt + 1} of 5", flush=True)
            self._sleep(60.0)
        raise ScanError(reason)

    def _fresh_clean(self, known: dict | None) -> dict | None:
        attributes = known["data"]["attributes"] if known else {}
        results = attributes.get("last_analysis_results")
        fresh = attributes.get("last_analysis_date", 0) > self._now() - FRESH
        return results if results and fresh and not flagged_by(results) else None

    def _start(self, path: Path, digest: str, known: dict | None) -> tuple[str, int | None]:
        """The analysis, and when the file was last analysed before it."""
        # A known file is analysed again: engines change their mind after a false positive report.
        previous = None
        if known is not None:
            previous = known["data"]["attributes"].get("last_analysis_date")
            answer = self._request("POST", f"{API}/files/{digest}/analyse", b"")
        else:
            url = f"{API}/files"
            if path.stat().st_size >= DIRECT_UPLOAD_LIMIT:
                target = self._request("GET", f"{API}/files/upload_url")
                if target is None:
                    raise ScanError("VirusTotal gave no upload address")
                url = target["data"]
            boundary = uuid.uuid4().hex
            head = (
                f"--{boundary}\r\n"
                f'Content-Disposition: form-data; name="file"; filename="{path.name}"\r\n'
                "Content-Type: application/octet-stream\r\n\r\n"
            )
            body = head.encode() + path.read_bytes() + f"\r\n--{boundary}--\r\n".encode()
            answer = self._request("POST", url, body, f"multipart/form-data; boundary={boundary}")
        if answer is None:
            raise ScanError("VirusTotal did not accept the file")
        return answer["data"]["id"], previous

    def scan_all(self, paths: list[Path]) -> dict[Path, dict | ScanError]:
        """Every engine's answer about each file. All are sent before waiting for any."""
        done: dict[Path, dict | ScanError] = {}
        waiting: dict[Path, tuple[str, str, int | None]] = {}
        for path in paths:
            try:
                with path.open("rb") as file:
                    digest = hashlib.file_digest(file, "sha256").hexdigest()
                known = self._request("GET", f"{API}/files/{digest}")
                if results := self._fresh_clean(known):
                    done[path] = {"sha256": digest, "results": results}
                    print(f"{path.name}: already scanned {REPORT}{digest}", flush=True)
                    continue
                waiting[path] = (digest, *self._start(path, digest, known))
                print(f"{path.name}: sent {REPORT}{digest}", flush=True)
            except ScanError as error:
                done[path] = error
        sent = self._clock()
        while waiting and self._clock() < sent + SCAN_LIMIT:
            self._sleep(POLL_GAP)
            for path, (digest, analysis, previous) in list(waiting.items()):
                try:
                    results = self._results(analysis)
                    if results is None and self._clock() > sent + REPORT_AFTER:
                        results = self._report(digest, previous)
                    if results is None:
                        print(f"{path.name}: not finished", flush=True)
                except ScanError as error:
                    done[path] = error
                else:
                    if results is None:
                        continue
                    done[path] = {"sha256": digest, "results": results}
                del waiting[path]
                print(f"{path.name}: finished", flush=True)
        done.update(dict.fromkeys(waiting, ScanError("VirusTotal did not finish in time")))
        return done

    def _results(self, analysis: str) -> dict | None:
        """The engines' answers, or None while they work."""
        answer = self._request("GET", f"{API}/analyses/{analysis}")
        if not answer or answer["data"]["attributes"]["status"] != "completed":
            return None
        if not (results := answer["data"]["attributes"]["results"]):
            raise ScanError("VirusTotal returned no engine results")
        return results

    def _report(self, digest: str, previous: int | None) -> dict | None:
        """The answers in the file's own report, if newer than before this scan."""
        answer = self._request("GET", f"{API}/files/{digest}")
        attributes = answer["data"]["attributes"] if answer else {}
        if attributes.get("last_analysis_date") in (None, previous):
            return None
        return attributes.get("last_analysis_results") or None


def flagged_by(results: dict) -> dict[str, str]:
    return {
        engine: verdict.get("result") or verdict["category"]
        for engine, verdict in sorted(results.items())
        if verdict["category"] in FLAGGED
    }


def blocks(flags: dict[str, str]) -> bool:
    return BLOCKING_ENGINE in flags or len(flags) >= BLOCKING_COUNT


def annotate(level: str, message: str) -> None:
    print(
        f"::{level} title=VirusTotal::{message.replace('%', '%25').replace(chr(10), '%0A')}",
        flush=True,
    )


def main(argv: list[str], client: Client | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--report-only", action="store_true", help="never fail because of a detection"
    )
    parser.add_argument("--optional", nargs="+", type=Path, default=[], metavar="FILE")
    parser.add_argument("files", nargs="+", type=Path)
    options = parser.parse_args(argv)
    if client is None:
        key = os.environ.get("VIRUSTOTAL_API_KEY", "").strip()
        if not key:
            annotate("error", "The repository secret VIRUSTOTAL_API_KEY is missing")
            return 1
        client = Client(key)

    failed = False
    rows = ["| File | Flagged | Engines |", "| --- | --- | --- |"]
    files = [*options.files, *options.optional]
    scans = client.scan_all(files)
    for path in files:
        scan = scans[path]
        if isinstance(scan, ScanError):
            optional = path in options.optional
            annotate("warning" if optional else "error", f"{path.name}: {scan}")
            rows.append(f"| {path.name} | not scanned | {scan} |")
            failed |= not optional
            continue
        flags = flagged_by(scan["results"])
        checked = sum(
            v["category"] in (*FLAGGED, "undetected", "harmless") for v in scan["results"].values()
        )
        link = REPORT + scan["sha256"]
        names = ", ".join(f"{engine}: {result}" for engine, result in flags.items())
        blocking = blocks(flags)
        level = (
            "error" if blocking and not options.report_only else "warning" if flags else "notice"
        )
        annotate(level, f"{path.name}: {len(flags)}/{checked} {names} {link}")
        rows.append(
            f"| [{path.name}]({link}) | {len(flags)} / {checked} | {names.replace('|', '/')} |"
        )
        failed |= blocking and not options.report_only

    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(summary, "a", encoding="utf-8") as file:
            file.write("## VirusTotal\n\n" + "\n".join(rows) + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
