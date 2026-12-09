#!/usr/bin/env python3
"""Check pull requests for new Cargo findings or prepare compatible lockfile fixes.

Requires Python 3.11+ and cargo-audit. A nonzero exit blocks publication, including
when some fixes succeeded but other advisories still need manual intervention.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
# Conservative SPDX allowlist: unfamiliar licenses/exception expressions need review.
PERMISSIVE = {
    "MIT", "MIT-0", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "0BSD",
    "ISC", "Zlib", "Unicode-3.0", "Unicode-DFS-2016", "BSL-1.0", "Unlicense",
    "CC0-1.0", "BlueOak-1.0.0",
}


def run(command: list[str], repository: Path) -> subprocess.CompletedProcess:
    return subprocess.run(
        command, cwd=repository, capture_output=True, text=True, timeout=300,
        check=False,
    )


def checked(command: list[str], repository: Path, runner=run) -> str:
    result = runner(command, repository)
    if result.returncode:
        raise RuntimeError(f"Command failed: {' '.join(command)}")
    return result.stdout


def audit(repository: Path, runner=run, *, fetch: bool) -> tuple[dict, bool]:
    command = ["cargo", "audit", "--deny", "warnings", "--json", "--color", "never"]
    if not fetch:
        command.append("--no-fetch")
    result = runner(command, repository)
    # cargo-audit can emit apparently valid JSON even when yank checks failed.
    if any(line.startswith(("error:", "warning: couldn't")) for line in result.stderr.splitlines()):
        raise RuntimeError(f"Cargo audit could not complete: {result.stderr.strip()}")
    report = json.loads(result.stdout)
    vulnerabilities = report["vulnerabilities"]
    findings = vulnerabilities["list"]
    warnings = report["warnings"]
    if (
        not isinstance(findings, list) or not isinstance(warnings, dict)
        or vulnerabilities["count"] != len(findings)
        or vulnerabilities["found"] != bool(findings)
        or any(not isinstance(entries, list) for entries in warnings.values())
        or result.returncode not in (0, 1)
        or (result.returncode == 1 and not findings and not any(warnings.values()))
        or (result.returncode == 0 and findings)
        or report.get("error")
        or report.get("settings", {}).get("ignore")
        or report.get("settings", {}).get("severity")
        or report.get("settings", {}).get("target_arch")
        or report.get("settings", {}).get("target_os")
    ):
        raise RuntimeError("Invalid audit result or suppressed advisories; refusing publication")
    return report, result.returncode == 0 and not any(warnings.values())


def identity(package: dict) -> tuple[str, str, str | None]:
    return package["name"], package["version"], package.get("source")


def packages(lockfile: bytes | str) -> set[tuple[str, str, str | None]]:
    text = lockfile.decode() if isinstance(lockfile, bytes) else lockfile
    return {identity(package) for package in tomllib.loads(text)["package"]}


def release(version: str) -> tuple[int, int, int]:
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise RuntimeError(f"Prerelease or unfamiliar version needs manual review: {version}")
    return tuple(int(part) for part in version.split("."))


def compatible(old: str, new: str) -> bool:
    before, after = release(old), release(new)
    width = 1 if before[0] else (2 if before[1] else 3)
    return after[:width] == before[:width]


def permissive(expression: str | None) -> bool:
    if not expression:
        return False
    tokens = re.findall(r"[A-Za-z0-9.+-]+|[()]", expression)
    if "".join(tokens) != re.sub(r"\s+", "", expression):
        return False
    expecting_license, depth = True, 0
    for token in tokens:
        if token == "(" and expecting_license:
            depth += 1
        elif token in PERMISSIVE and expecting_license:
            expecting_license = False
        elif token in {"AND", "OR"} and not expecting_license:
            expecting_license = True
        elif token == ")" and not expecting_license and depth:
            depth -= 1
        else:
            return False
    return not expecting_license and depth == 0


def validate_changes(before: bytes, after: bytes, metadata: dict, msrv: str) -> None:
    old, new = packages(before), packages(after)
    # Existing git/path dependencies may not be refreshed by this automation.
    if {entry for entry in old if entry[2] != REGISTRY} != {
        entry for entry in new if entry[2] != REGISTRY
    }:
        raise RuntimeError("A non-crates.io dependency changed; manual review required")
    resolved = {identity(package): package for package in metadata["packages"]}
    for entry in new - old:
        package = resolved[entry]
        if not permissive(package.get("license")):
            raise RuntimeError(f"License needs manual review: {entry[0]} {entry[1]}")
        minimum = package.get("rust_version")
        if minimum and release(minimum if minimum.count(".") == 2 else minimum + ".0") > release(msrv):
            raise RuntimeError(f"Rust version exceeds project MSRV: {entry[0]} {entry[1]}")


def targets(report: dict) -> list[tuple[tuple[str, str, str | None], str | None]]:
    # Use published stable lower bounds, not an unconstrained dependency refresh.
    # cargo update without --precise can retain a vulnerable transitive crate when
    # its fix needs a newer dependency that the conservative resolver keeps locked.
    selected = {}
    for finding in report["vulnerabilities"]["list"]:
        key = identity(finding["package"])
        if key[2] != REGISTRY:
            continue
        candidates = []
        for requirement in finding["versions"]["patched"]:
            match = re.match(r"^(?:>=|\^|~|=)?\s*(\d+\.\d+\.\d+)(?=\s*(?:,|$))", requirement)
            if match and compatible(key[1], match[1]) and release(match[1]) > release(key[1]):
                candidates.append(match[1])
        if candidates:
            candidate = min(candidates, key=release)
            selected[key] = max(candidate, selected.get(key, candidate), key=release)
    # Cargo skips yanked releases when resolving a targeted update, including when
    # the highest compatible non-yanked version is older than the locked version.
    for finding in report["warnings"].get("yanked", []):
        key = identity(finding["package"])
        if key[2] == REGISTRY:
            selected.setdefault(key, None)
    return sorted(selected.items())


def findings(report: dict):
    for entry in report["vulnerabilities"]["list"]:
        yield "vulnerability", entry["advisory"]["id"], identity(entry["package"])
    for kind, entries in report["warnings"].items():
        for entry in entries:
            advisory = entry["advisory"]
            label = kind if kind == "yanked" and advisory is None else advisory["id"]
            yield kind, label, identity(entry["package"])


def describe_finding(finding) -> str:
    kind, label, (name, version, _) = finding
    detail = f"{kind}: {label}" if kind != label else kind
    return f"- `{name} {version}`: `{detail}`"


def describe(report: dict) -> list[str]:
    return [describe_finding(finding) for finding in findings(report)]


def compare(base_lock: str, merge_lock: str, runner=run) -> tuple[list[str], bool]:
    base = packages(base_lock)
    proposed = packages(merge_lock)
    union = base | proposed
    if not base or not proposed:
        raise RuntimeError("Cannot compare empty Cargo lockfiles")

    # cargo-audit matches advisories and yanks by package identity. Audit the union
    # once so even crates that appear in both graphs use the same registry data.
    lock = ["version = 4"]
    for name, version, source in sorted(union, key=lambda package: (package[0], package[1], package[2] or "")):
        lock.extend(["", "[[package]]", f"name = {json.dumps(name)}", f"version = {json.dumps(version)}"])
        if source is not None:
            lock.append(f"source = {json.dumps(source, ensure_ascii=False)}")
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        # Force the scanner defaults rather than using a project/home audit.toml.
        (root / ".cargo").mkdir()
        (root / ".cargo" / "audit.toml").touch()
        (root / "Cargo.lock").write_text("\n".join(lock) + "\n", encoding="utf-8")
        report, _ = audit(root, runner, fetch=True)

    if report["lockfile"]["dependency-count"] != len(union):
        raise RuntimeError("Cargo audit did not scan all packages in the comparison")
    notes = ["# Cargo audit (pull request)"]
    new, existing, resolved = [], [], []
    for finding in findings(report):
        _, label, package = finding
        if not isinstance(label, str) or not label or package not in union:
            raise RuntimeError("Cargo audit returned an invalid finding for the comparison")
        if package not in base:
            new.append(describe_finding(finding))
        elif package in proposed:
            existing.append(describe_finding(finding))
        else:
            resolved.append(describe_finding(finding))
    for label, entries in [("New findings", new), ("Existing findings", existing), ("Resolved findings", resolved)]:
        notes.extend(["", f"## {label}", *(sorted(entries) or ["None."])])
    return notes, bool(new)


def prepare(repository: Path, report_file: Path, runner=run) -> bool:
    lock = repository / "Cargo.lock"
    if report_file.resolve() in {lock.resolve(), (repository / "Cargo.toml").resolve()}:
        raise RuntimeError("The report path must not overwrite a Cargo input file")
    original = lock.read_bytes()
    manifest = (repository / "Cargo.toml").read_bytes()
    notes = ["# Cargo security remediation", ""]
    mutated = False
    try:
        checked(["git", "diff", "--exit-code", "HEAD", "--", "Cargo.lock", "Cargo.toml"], repository, runner)
        initial, clean = audit(repository, runner, fetch=True)
        notes += ["## Initial findings", *describe(initial)]
        if clean:
            notes.append("No security findings; no dependency updates needed.")
            return False
        msrv = tomllib.loads(manifest.decode())["package"]["rust-version"]
        for (name, version, source), patched in targets(initial):
            if (name, version, source) not in packages(lock.read_bytes()):
                continue  # A previous update already replaced this transitive dependency.
            snapshot = lock.read_bytes()
            mutated = True
            command = ["cargo", "update", "--package", f"{name}@{version}",
                       "--config", 'resolver.incompatible-rust-versions="fallback"']
            if patched is not None:
                command.extend(["--precise", patched])
            result = runner(command, repository)
            if result.returncode:
                lock.write_bytes(snapshot)
                notes.append(f"- Could not resolve a compatible update for `{name} {version}`.")
                continue
            updated = packages(lock.read_bytes())
            if patched is not None:
                replacements = [patched] if (name, patched, source) in updated else []
            else:
                replacements = sorted(new for crate, new, registry in updated
                                      if crate == name and registry == source and compatible(version, new))
            if not replacements or (name, version, source) in updated:
                lock.write_bytes(snapshot)
                notes.append(f"- No compatible replacement for `{name} {version}` was selected.")
            else:
                reason = "yanked release" if patched is None else "RustSec patch"
                chosen = ", ".join(f"`{new}`" for new in replacements)
                notes.append(f"- Updated `{name}` from `{version}` to {chosen} ({reason}).")
        final, clean = audit(repository, runner, fetch=False)
        notes += ["", "## Remaining findings", *describe(final)]
        if not clean:
            raise RuntimeError("Strict audit still fails; remaining findings need manual intervention")
        if lock.read_bytes() != original:
            metadata = json.loads(checked(["cargo", "metadata", "--locked", "--format-version", "1"], repository, runner))
            validate_changes(original, lock.read_bytes(), metadata, msrv)
        if (repository / "Cargo.toml").read_bytes() != manifest:
            raise RuntimeError("Cargo.toml changed; lockfile-only remediation required")
        notes += ["All findings resolved. Normal CI and human review are still required.", "",
                  "This PR is maintained by the scheduled security workflow; do not edit its bot-owned branch."]
        return lock.read_bytes() != original
    except Exception as error:
        if mutated:
            lock.write_bytes(original)
        notes += ["", f"Blocked: {error}"]
        raise
    finally:
        report_file.write_text("\n".join(notes) + "\n", encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", type=Path, default=Path.cwd())
    parser.add_argument("--report", type=Path, required=True)
    parser.add_argument("--compare-base", help="Compare HEAD with this Git revision instead of preparing updates")
    args = parser.parse_args()
    repository = args.repository.resolve()
    try:
        if args.compare_base is not None:
            if args.report.resolve() in {repository / "Cargo.lock", repository / "Cargo.toml"}:
                raise RuntimeError("The report path must not overwrite a Cargo input file")
            locks = [checked(["git", "show", "--end-of-options", f"{rev}:Cargo.lock"], repository)
                     for rev in (args.compare_base, "HEAD")]
            notes, blocked = compare(*locks)
            args.report.write_text("\n".join(notes) + "\n", encoding="utf-8")
            return int(blocked)
        changed = prepare(repository, args.report)
    except (RuntimeError, ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError) as error:
        action = "Cargo audit comparison failed" if args.compare_base is not None else "Security remediation blocked"
        print(f"{action}: {error}", file=sys.stderr)
        return 1
    print(json.dumps({"changed": changed, "audit_clean": True}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
