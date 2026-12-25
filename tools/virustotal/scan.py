"""Scan files with VirusTotal and decide whether a release may go out.

    VIRUSTOTAL_API_KEY=... python scan.py [--report-only] FILE...

Stops the release (exit code 1) when Microsoft or at least two engines flag a file; a single other
engine is only a warning. A scan that could not be finished also fails: run the job again.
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
REQUEST_GAP = 16.0
POLL_GAP = 45.0
SCAN_LIMIT = 45 * 60.0
BLOCKING_COUNT = 2
BLOCKING_ENGINE = "Microsoft"
FLAGGED = ("malicious", "suspicious")


class ScanError(Exception):
    pass


class Client:
    def __init__(
        self, key: str, opener=urllib.request.urlopen, sleep=time.sleep, clock=time.monotonic
    ):
        self._key = key
        self._open = opener
        self._sleep = sleep
        self._clock = clock
        self._last: float | None = None

    def _request(
        self, method: str, url: str, body: bytes | None = None, content_type: str | None = None
    ):
        """The JSON answer, or None for 404."""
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

    def _start(self, path: Path, digest: str) -> str:
        # A known file is analysed again: engines change their mind after a false positive report.
        if self._request("GET", f"{API}/files/{digest}") is not None:
            answer = self._request("POST", f"{API}/files/{digest}/analyse", b"")
        else:
            target = self._request("GET", f"{API}/files/upload_url")
            if target is None:
                raise ScanError("VirusTotal gave no upload address")
            boundary = uuid.uuid4().hex
            head = (
                f"--{boundary}\r\n"
                f'Content-Disposition: form-data; name="file"; filename="{path.name}"\r\n'
                "Content-Type: application/octet-stream\r\n\r\n"
            )
            body = head.encode() + path.read_bytes() + f"\r\n--{boundary}--\r\n".encode()
            answer = self._request(
                "POST", target["data"], body, f"multipart/form-data; boundary={boundary}"
            )
        if answer is None:
            raise ScanError("VirusTotal did not accept the file")
        return answer["data"]["id"]

    def scan(self, path: Path) -> dict:
        """Every engine's answer about the file, by engine name."""
        with path.open("rb") as file:
            digest = hashlib.file_digest(file, "sha256").hexdigest()
        analysis = self._start(path, digest)
        deadline = self._clock() + SCAN_LIMIT
        while self._clock() < deadline:
            self._sleep(POLL_GAP)
            answer = self._request("GET", f"{API}/analyses/{analysis}")
            if answer and answer["data"]["attributes"]["status"] == "completed":
                results = answer["data"]["attributes"]["results"]
                if not results:
                    raise ScanError("VirusTotal returned no engine results")
                return {"sha256": digest, "results": results}
        raise ScanError("VirusTotal did not finish in time")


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
    for path in options.files:
        try:
            scan = client.scan(path)
        except ScanError as error:
            annotate("error", f"{path.name}: {error}")
            rows.append(f"| {path.name} | not scanned | {error} |")
            failed = True
            continue
        flags = flagged_by(scan["results"])
        checked = sum(
            v["category"] in (*FLAGGED, "undetected", "harmless") for v in scan["results"].values()
        )
        link = f"https://www.virustotal.com/gui/file/{scan['sha256']}"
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
