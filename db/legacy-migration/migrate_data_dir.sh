#!/usr/bin/env bash
# Lossless, sanitized, idempotent data directory migration from legacy DOJ
# (`distributed-oj/`) to Rhenium `DATA_DIR` (default: /data/rhenium).
#
# Directory mapping:
#   <SRC>/judge/testcase/problem_* -> <DST>/judge/testcase/problem_*
#       - Copies direct regular files only (skips nested dirs like stray repos/data/)
#       - Skips symlinks, archive blobs (.zip/.7z/.tar/.gz/.rar), and legacy `info` (unless --keep-info)
#       - Deterministically sanitizes filenames violating Rhenium `validate_safe_filename`
#         while preserving .in/.out stem pairing, writing `<DST>/tmp/testcase_rename_map.json`
#   <SRC>/upload/problem/          -> <DST>/upload/problem/
#   <SRC>/upload/contest/          -> <DST>/upload/contest/
#   <SRC>/issue/file/              -> <DST>/upload/issue/
#       - Verifies magic bytes match Rhenium `detect_image_format` (JPEG/PNG/GIF/WebP)
#       - Skips non-image/corrupted/disguised files (e.g. PHP disguised as .png)
#       - Auto-fixes mismatched extensions (e.g. WebP saved as .png -> .webp)
#         and writes `<DST>/tmp/media_rename_map.json` for `rewrite_media_urls.py`
#
# Permissions & base dirs:
#   - Initializes <DST>/upload/{site,problem,contest,issue,avatar}, judge/testcase, tmp
#   - Normalizes directory modes to 0755 and file modes to 0644 (fixes legacy 0700 testcases)
#   - Optionally applies `--chown 10001:10001` (matching Docker rhenium-api / rhenium-judger UID)

set -euo pipefail

exec python3 - "$@" <<'PY'
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

DEFAULT_SOURCE_DIR = "/home/thackerayenoch/桌面/distributed-oj"
DEFAULT_TARGET_DIR = "/data/rhenium"

MAX_FILENAME_LEN = 128
MAX_IMAGE_BYTES = 10 * 1024 * 1024
MAX_TESTCASE_BYTES = 64 * 1024 * 1024

SAFE_FILENAME_RE = re.compile(r"^[A-Za-z0-9_][A-Za-z0-9_-]*\.[A-Za-z0-9]+$")
PROBLEM_DIR_RE = re.compile(r"^problem_(\d+)$")
ARCHIVE_EXTS = frozenset({"zip", "7z", "tar", "gz", "tgz", "bz2", "xz", "rar"})

EXT_TO_FORMAT: dict[str, str] = {
    "jpg": "jpg",
    "jpeg": "jpg",
    "png": "png",
    "gif": "gif",
    "webp": "webp",
}

IMAGE_MAPPINGS: tuple[tuple[str, str, str, str], ...] = (
    ("upload/problem", "upload/problem", "problem", "Problem images"),
    ("upload/contest", "upload/contest", "contest", "Contest images"),
    ("issue/file", "upload/issue", "issue", "Issue images"),
)


def detect_image_format(head: bytes) -> str | None:
    """Exact mirror of rhenium_infra::storage::detect_image_format."""
    if head.startswith(b"\xff\xd8\xff"):
        return "jpg"
    if head.startswith(b"\x89PNG\r\n\x1a\n"):
        return "png"
    if head.startswith((b"GIF87a", b"GIF89a")):
        return "gif"
    if len(head) >= 12 and head[0:4] == b"RIFF" and head[8:12] == b"WEBP":
        return "webp"
    return None


def is_safe_filename(name: str) -> bool:
    """Exact mirror of rhenium_infra::storage::validate_safe_filename."""
    return len(name) <= MAX_FILENAME_LEN and name.isascii() and bool(SAFE_FILENAME_RE.match(name))


def sanitize_stem(raw_stem: str, existing_names: set[str], ext: str) -> str:
    """Build a deterministic, collision-free ASCII stem safe for Rhenium."""
    digest = hashlib.sha256(raw_stem.encode("utf-8", errors="surrogateescape")).hexdigest()[:8]
    ascii_parts = re.findall(r"[A-Za-z0-9]+", raw_stem)
    prefix = "_".join(ascii_parts)[:40].strip("_")
    if not prefix or not (prefix[0].isalnum() or prefix[0] == "_"):
        prefix = "case"
    base = f"{prefix}_{digest}"
    candidate = base
    counter = 2
    while f"{candidate}.{ext}" in existing_names:
        candidate = f"{base}_{counter}"
        counter += 1
    return candidate


def copy_if_needed(src: Path, dst: Path, dry_run: bool) -> bool:
    """Copy file preserving mtime and normalizing mode to 0644. Returns True if written."""
    if dry_run:
        return True
    src_stat = src.stat()
    need_copy = True
    if dst.exists() and not dst.is_symlink():
        dst_stat = dst.stat()
        if dst_stat.st_size == src_stat.st_size and int(dst_stat.st_mtime) == int(src_stat.st_mtime):
            need_copy = False
    if need_copy:
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)
    os.chmod(dst, 0o644)
    return need_copy


@dataclass
class CategoryReport:
    label: str
    source_files: int = 0
    copied_ok: int = 0
    renamed: int = 0
    skipped_invalid: int = 0
    skipped_noise: int = 0
    skipped_dirs: int = 0
    warnings: list[str] = field(default_factory=list)


def migrate_images(
    source_root: Path,
    target_root: Path,
    dry_run: bool,
) -> tuple[list[CategoryReport], list[dict[str, str]]]:
    reports: list[CategoryReport] = []
    rename_entries: list[dict[str, str]] = []

    for src_rel, dst_rel, category, label in IMAGE_MAPPINGS:
        report = CategoryReport(label=label)
        src_dir = source_root / src_rel
        dst_dir = target_root / dst_rel

        if not src_dir.is_dir():
            report.warnings.append(f"source directory not found: {src_dir}")
            reports.append(report)
            continue

        print(f"[SYNC] {label}")
        print(f"       {src_dir}/  ->  {dst_dir}/")

        if not dry_run:
            dst_dir.mkdir(parents=True, exist_ok=True)
            os.chmod(dst_dir, 0o755)

        entries = sorted(src_dir.iterdir(), key=lambda p: p.name)
        reserved_names: set[str] = set()
        # Reserve names of already-valid matching files first so renames never collide with them.
        valid_direct: list[tuple[Path, str, str]] = []
        needs_rename: list[tuple[Path, str, str]] = []

        for entry in entries:
            if entry.is_symlink():
                report.skipped_invalid += 1
                print(f"  [SKIP symlink] {entry.name}")
                continue
            if entry.is_dir():
                report.skipped_dirs += 1
                print(f"  [SKIP subdir]  {entry.name}/")
                continue
            if not entry.is_file():
                report.skipped_invalid += 1
                continue

            report.source_files += 1
            size = entry.stat().st_size
            if size == 0 or size > MAX_IMAGE_BYTES:
                report.skipped_invalid += 1
                print(f"  [SKIP size]    {entry.name} ({size} bytes; limit {MAX_IMAGE_BYTES})")
                continue

            with entry.open("rb") as fh:
                head = fh.read(16)
            detected = detect_image_format(head)
            if detected is None:
                report.skipped_invalid += 1
                magic_hex = head[:8].hex()
                print(f"  [SKIP invalid] {entry.name} (not JPEG/PNG/GIF/WebP, magic={magic_hex})")
                continue

            orig_ext = entry.suffix.lstrip(".").lower()
            declared = EXT_TO_FORMAT.get(orig_ext)
            if declared == detected and is_safe_filename(entry.name):
                reserved_names.add(entry.name)
                valid_direct.append((entry, entry.name, detected))
            else:
                needs_rename.append((entry, declared or orig_ext or "none", detected))

        for src_path, dst_name, _detected in valid_direct:
            copy_if_needed(src_path, dst_dir / dst_name, dry_run)
            report.copied_ok += 1

        for src_path, old_fmt, detected in needs_rename:
            stem = src_path.stem
            if is_safe_filename(f"{stem}.{detected}") and f"{stem}.{detected}" not in reserved_names:
                new_name = f"{stem}.{detected}"
            else:
                safe_stem = sanitize_stem(stem, reserved_names, detected)
                new_name = f"{safe_stem}.{detected}"
            reserved_names.add(new_name)
            copy_if_needed(src_path, dst_dir / new_name, dry_run)
            report.copied_ok += 1
            report.renamed += 1
            rename_entries.append(
                {
                    "category": category,
                    "old_name": src_path.name,
                    "new_name": new_name,
                    "declared_format": old_fmt,
                    "detected_format": detected,
                }
            )
            print(f"  [RENAME {old_fmt}->{detected}] {src_path.name} -> {new_name}")

        print()
        reports.append(report)

    return reports, rename_entries


def migrate_testcases(
    source_root: Path,
    target_root: Path,
    dry_run: bool,
    keep_info: bool,
) -> tuple[CategoryReport, list[dict[str, object]]]:
    report = CategoryReport(label="Testcases (problem_*)")
    rename_entries: list[dict[str, object]] = []

    src_tc = source_root / "judge" / "testcase"
    dst_tc = target_root / "judge" / "testcase"

    if not src_tc.is_dir():
        report.warnings.append(f"source directory not found: {src_tc}")
        return report, rename_entries

    print(f"[SYNC] {report.label}")
    print(f"       {src_tc}/  ->  {dst_tc}/")

    if not dry_run:
        dst_tc.mkdir(parents=True, exist_ok=True)
        os.chmod(dst_tc, 0o755)

    present_problems: set[str] = set()

    for entry in sorted(src_tc.iterdir(), key=lambda p: p.name):
        if entry.is_symlink():
            report.skipped_invalid += 1
            print(f"  [SKIP symlink] {entry.name}")
            continue
        m = PROBLEM_DIR_RE.fullmatch(entry.name)
        if not entry.is_dir() or not m:
            report.skipped_noise += 1
            print(f"  [SKIP root]    {entry.name}")
            continue

        problem_id = int(m.group(1))
        present_problems.add(entry.name)
        dst_pdir = dst_tc / entry.name
        if not dry_run:
            dst_pdir.mkdir(parents=True, exist_ok=True)
            os.chmod(dst_pdir, 0o755)

        children = sorted(entry.iterdir(), key=lambda p: p.name)
        reserved_names: set[str] = set()
        direct_files: list[Path] = []
        unsafe_files: list[Path] = []

        for child in children:
            if child.is_symlink():
                report.skipped_invalid += 1
                print(f"  [SKIP symlink] {entry.name}/{child.name}")
                continue
            if child.is_dir():
                report.skipped_dirs += 1
                continue
            if not child.is_file():
                report.skipped_invalid += 1
                continue

            report.source_files += 1
            if child.name == "info" and not keep_info:
                report.skipped_noise += 1
                continue

            ext = child.suffix.lstrip(".").lower() if "." in child.name else ""
            if ext in ARCHIVE_EXTS:
                report.skipped_noise += 1
                print(f"  [SKIP archive] {entry.name}/{child.name}")
                continue

            size = child.stat().st_size
            if size > MAX_TESTCASE_BYTES:
                report.skipped_invalid += 1
                print(f"  [SKIP >64MiB]  {entry.name}/{child.name} ({size} bytes)")
                continue

            if child.name == "info" or is_safe_filename(child.name):
                reserved_names.add(child.name)
                direct_files.append(child)
            else:
                unsafe_files.append(child)

        for src_file in direct_files:
            copy_if_needed(src_file, dst_pdir / src_file.name, dry_run)
            report.copied_ok += 1

        # Group unsafe filenames by stem so paired .in / .out receive the exact same sanitized stem.
        stem_groups: dict[str, list[tuple[Path, str]]] = {}
        for src_file in unsafe_files:
            if "." in src_file.name:
                raw_stem, raw_ext = src_file.name.rsplit(".", 1)
                clean_ext = re.sub(r"[^A-Za-z0-9]", "", raw_ext) or "dat"
            else:
                raw_stem, clean_ext = src_file.name, "dat"
            stem_groups.setdefault(raw_stem, []).append((src_file, clean_ext))

        for raw_stem in sorted(stem_groups.keys()):
            group = stem_groups[raw_stem]
            # Pick a single safe stem that does not collide for any extension in the group.
            first_ext = group[0][1]
            safe_stem = sanitize_stem(raw_stem, reserved_names, first_ext)
            counter = 2
            while any(f"{safe_stem}.{ext}" in reserved_names for _, ext in group):
                safe_stem = f"{safe_stem}_{counter}"
                counter += 1
            for src_file, clean_ext in group:
                new_name = f"{safe_stem}.{clean_ext}"
                reserved_names.add(new_name)
                copy_if_needed(src_file, dst_pdir / new_name, dry_run)
                report.copied_ok += 1
                report.renamed += 1
                rename_entries.append(
                    {
                        "problem_id": problem_id,
                        "old_name": src_file.name,
                        "new_name": new_name,
                    }
                )
            print(
                f"  [SANITIZE]     {entry.name}: {raw_stem}.* -> {safe_stem}.* "
                f"({len(group)} file(s))"
            )

    if report.skipped_dirs:
        print(f"  [INFO] Skipped {report.skipped_dirs} nested subdirectory(ies) inside problem_* dirs")
    if report.skipped_noise and not keep_info:
        print(f"  [INFO] Skipped {report.skipped_noise} legacy noise file(s) (info / archives / non-problem entries)")

    # Advisory check for problems present only in legacy judge/testcasebak/
    bak_tc = source_root / "judge" / "testcasebak"
    if bak_tc.is_dir():
        bak_only = sorted(
            p.name
            for p in bak_tc.iterdir()
            if p.is_dir() and PROBLEM_DIR_RE.fullmatch(p.name) and p.name not in present_problems
        )
        if bak_only:
            msg = f"Problems present only in judge/testcasebak/ (not in judge/testcase/): {', '.join(bak_only)}"
            report.warnings.append(msg)
            print(f"  [WARN] {msg}")

    print()
    return report, rename_entries


def verify_target(target_root: Path, keep_info: bool) -> list[str]:
    """Post-copy verification against Rhenium runtime validation rules."""
    errors: list[str] = []

    for _, dst_rel, _cat, _label in IMAGE_MAPPINGS:
        dst_dir = target_root / dst_rel
        if not dst_dir.is_dir():
            continue
        for item in sorted(dst_dir.iterdir(), key=lambda p: p.name):
            if item.is_symlink() or not item.is_file():
                errors.append(f"Non-regular entry in {dst_rel}: {item.name}")
                continue
            if not is_safe_filename(item.name):
                errors.append(f"Unsafe image filename in {dst_rel}: {item.name}")
                continue
            size = item.stat().st_size
            if size == 0 or size > MAX_IMAGE_BYTES:
                errors.append(f"Invalid image size in {dst_rel}/{item.name}: {size}")
                continue
            ext = item.suffix.lstrip(".").lower()
            declared = EXT_TO_FORMAT.get(ext)
            with item.open("rb") as fh:
                detected = detect_image_format(fh.read(16))
            if declared is None or detected != declared:
                errors.append(f"Image magic mismatch in {dst_rel}/{item.name}: ext={ext} detected={detected}")

    dst_tc = target_root / "judge" / "testcase"
    if dst_tc.is_dir():
        mode = stat.S_IMODE(dst_tc.stat().st_mode)
        if mode & 0o555 != 0o555:
            errors.append(f"{dst_tc} mode is {oct(mode)}, expected readable/traversable (>= 0o755)")
        for pdir in sorted(dst_tc.iterdir(), key=lambda p: p.name):
            if not pdir.is_dir() or not PROBLEM_DIR_RE.fullmatch(pdir.name):
                errors.append(f"Unexpected entry under judge/testcase: {pdir.name}")
                continue
            pmode = stat.S_IMODE(pdir.stat().st_mode)
            if pmode & 0o555 != 0o555:
                errors.append(f"{pdir} mode is {oct(pmode)}, expected >= 0o755")
            for item in pdir.iterdir():
                if item.is_symlink() or not item.is_file():
                    errors.append(f"Non-regular entry in {pdir.name}: {item.name}")
                    continue
                if item.name == "info" and keep_info:
                    continue
                if not is_safe_filename(item.name):
                    errors.append(f"Unsafe testcase filename in {pdir.name}: {item.name}")
                if item.stat().st_size > MAX_TESTCASE_BYTES:
                    errors.append(f"Oversized testcase in {pdir.name}/{item.name}")

    return errors


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(
        prog="migrate_data_dir.sh",
        description="Sanitized, lossless data directory migration from legacy DOJ to Rhenium DATA_DIR.",
    )
    p.add_argument(
        "--source-dir",
        default=DEFAULT_SOURCE_DIR,
        help=f"Legacy DOJ data root (default: {DEFAULT_SOURCE_DIR})",
    )
    p.add_argument(
        "--target-dir",
        default=DEFAULT_TARGET_DIR,
        help=f"Rhenium DATA_DIR target (default: {DEFAULT_TARGET_DIR})",
    )
    p.add_argument(
        "--chown",
        default="",
        metavar="USER:GROUP",
        help="Optional ownership applied to TARGET_DIR after copy (e.g. 10001:10001 for Docker rhenium containers)",
    )
    p.add_argument(
        "--keep-info",
        action="store_true",
        help="Keep legacy `info` files inside judge/testcase/problem_* (skipped by default)",
    )
    p.add_argument(
        "--media-rename-map",
        default="",
        metavar="FILE",
        help="Output JSON path for corrected image renames (default: <TARGET_DIR>/tmp/media_rename_map.json)",
    )
    p.add_argument(
        "--testcase-rename-map",
        default="",
        metavar="FILE",
        help="Output JSON path for sanitized testcase renames (default: <TARGET_DIR>/tmp/testcase_rename_map.json)",
    )
    p.add_argument(
        "--dry-run",
        action="store_true",
        help="Preview copy, sanitization, and rename plan without writing files",
    )
    return p.parse_args()


def main() -> int:
    args = parse_args()
    source_root = Path(args.source_dir.rstrip("/") or "/")
    target_root = Path(args.target_dir.rstrip("/") or "/")

    if not source_root.is_dir():
        print(f"ERROR: Source directory does not exist: {source_root}", file=sys.stderr)
        return 1
    if not target_root.is_absolute():
        print(f"ERROR: --target-dir must be an absolute path: {target_root}", file=sys.stderr)
        return 1

    media_map_path = (
        Path(args.media_rename_map) if args.media_rename_map else target_root / "tmp" / "media_rename_map.json"
    )
    tc_map_path = (
        Path(args.testcase_rename_map) if args.testcase_rename_map else target_root / "tmp" / "testcase_rename_map.json"
    )

    print("=== Rhenium Data Directory Migration ===")
    print(f"Source : {source_root}")
    print(f"Target : {target_root}")
    print(f"Mode   : {'DRY-RUN' if args.dry_run else 'COPY (non-destructive, sanitized)'}")
    print(f"Perms  : dirs=0755 files=0644" + (f" chown={args.chown}" if args.chown else ""))
    print()

    base_dirs = [
        target_root / "judge" / "testcase",
        target_root / "upload" / "site",
        target_root / "upload" / "problem",
        target_root / "upload" / "contest",
        target_root / "upload" / "issue",
        target_root / "upload" / "avatar",
        target_root / "tmp",
    ]
    if args.dry_run:
        print("[dry-run] Would ensure base directories (mode 0755):")
        for d in base_dirs:
            print(f"  - {d}")
        print()
    else:
        for d in base_dirs:
            d.mkdir(parents=True, exist_ok=True)
        for d in [target_root, target_root / "judge", target_root / "upload", *base_dirs]:
            if d.is_dir():
                os.chmod(d, 0o755)

    tc_report, tc_renames = migrate_testcases(source_root, target_root, args.dry_run, args.keep_info)
    img_reports, media_renames = migrate_images(source_root, target_root, args.dry_run)
    all_reports = [tc_report, *img_reports]

    if args.dry_run:
        print(f"[dry-run] Would write {len(media_renames)} media rename(s) -> {media_map_path}")
        print(f"[dry-run] Would write {len(tc_renames)} testcase rename(s) -> {tc_map_path}")
        if args.chown:
            print(f"[dry-run] Would run: chown -R {args.chown} {target_root}")
    else:
        media_map_path.parent.mkdir(parents=True, exist_ok=True)
        media_map_path.write_text(json.dumps(media_renames, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        os.chmod(media_map_path, 0o644)

        tc_map_path.parent.mkdir(parents=True, exist_ok=True)
        tc_map_path.write_text(json.dumps(tc_renames, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        os.chmod(tc_map_path, 0o644)

        print(f"[MANIFEST] Media renames    : {len(media_renames)} -> {media_map_path}")
        print(f"[MANIFEST] Testcase renames : {len(tc_renames)} -> {tc_map_path}")

        if args.chown:
            print(f"[CHOWN] chown -R {args.chown} {target_root}")
            subprocess.run(["chown", "-R", args.chown, str(target_root)], check=True)

    print("\n=== Migration Summary ===")
    print(
        f"{'Category':<24} {'Source':>8} {'Copied':>8} {'Renamed':>8} "
        f"{'Invalid':>8} {'Noise':>8} {'Subdirs':>8}"
    )
    print("-" * 78)
    for r in all_reports:
        print(
            f"{r.label:<24} {r.source_files:>8} {r.copied_ok:>8} {r.renamed:>8} "
            f"{r.skipped_invalid:>8} {r.skipped_noise:>8} {r.skipped_dirs:>8}"
        )

    all_warnings = [w for r in all_reports for w in r.warnings]
    if all_warnings:
        print("\nWarnings:")
        for w in all_warnings:
            print(f"  - {w}")

    if not args.dry_run:
        print("\n=== Post-Copy Rhenium Validation ===")
        errors = verify_target(target_root, args.keep_info)
        if errors:
            for err in errors[:30]:
                print(f"  ERROR: {err}", file=sys.stderr)
            if len(errors) > 30:
                print(f"  ... and {len(errors) - 30} more error(s)", file=sys.stderr)
            return 1
        print("OK: All copied images pass magic/extension/filename checks and all testcases pass filename/mode/size checks.")

    print(
        "\nNext step: run db/legacy-migration/rewrite_media_urls.py with:\n"
        f"  --media-rename-map {media_map_path}\n"
        f"  --testcase-rename-map {tc_map_path}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
PY
