#!/usr/bin/env python3
"""hh-pii-v1 personal-data scanner (HHHuang public MIT suite, hh-spec-v5).

Stdlib only, no network. Scans tracked text files for high-confidence
personal-data patterns (Taiwan national ID with checksum, Taiwan mobile,
email, payment-card number with Luhn). Findings print file:line:type
only -- the matched value is never printed or logged. Findings in
test/fixture/example paths, or lines marked synthetic/example, are
reported as REVIEW and do not fail the gate. Exit 1 on real findings.
Usage: check_pii.py [repo_dir] [--json]
"""
import json, os, re, subprocess, sys

SKIP_SUFFIX = {".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".woff",
               ".woff2", ".gz", ".zip", ".pdf", ".parquet", ".pmtiles",
               ".lock", ".mp4", ".kdbx"}
ALLOW_LINE = ("example.com", "example.org", "synthetic", "placeholder",
              "pii-allow", "範例", "合成", "0900-000", "0900000000",
              "example.gov.tw", "@2x.", "@3x.")
REVIEW_PATH = ("test", "fixture", "example", "eval.rs", "redact.rs",
               "check_pii.py")

ID_RE = re.compile(r"\b[A-Z][12]\d{8}\b")
MOBILE_RE = re.compile(r"\b09\d{2}[- ]?\d{3}[- ]?\d{3}\b")
EMAIL_RE = re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b")
CARD_RE = re.compile(r"\b(?:\d[ -]?){13,19}\b")

_ID_LETTER = {c: i + 10 for i, c in enumerate("ABCDEFGHJKLMNPQRSTUVXYWZIO")}

def tw_id_ok(s):
    n = _ID_LETTER.get(s[0])
    if n is None:
        return False
    digits = [n // 10, n % 10] + [int(c) for c in s[1:]]
    weights = [1, 9, 8, 7, 6, 5, 4, 3, 2, 1, 1]
    return sum(d * w for d, w in zip(digits, weights)) % 10 == 0

def luhn_ok(s):
    ds = [int(c) for c in s if c.isdigit()]
    if not 13 <= len(ds) <= 19 or len(set(ds)) == 1:
        return False
    total, alt = 0, False
    for d in reversed(ds):
        if alt:
            d = d * 2 - 9 if d * 2 > 9 else d * 2
        total += d
        alt = not alt
    return total % 10 == 0

def tracked_files(root):
    try:
        out = subprocess.run(["git", "-C", root, "ls-files"], timeout=30,
                             capture_output=True, text=True)
        if out.returncode == 0 and out.stdout.strip():
            return out.stdout.splitlines()
    except Exception:
        pass
    files = []
    for dp, dns, fns in os.walk(root):
        dns[:] = [d for d in dns if d not in (".git", "target")]
        for fn in fns:
            files.append(os.path.relpath(os.path.join(dp, fn), root))
    return files

def scan(root):
    findings, review = [], []
    for rel in tracked_files(root):
        p = os.path.join(root, rel)
        if os.path.splitext(rel)[1].lower() in SKIP_SUFFIX:
            continue
        try:
            if os.path.getsize(p) > 2_000_000:
                continue
            with open(p, encoding="utf-8", errors="ignore") as f:
                lines = f.read().splitlines()
        except OSError:
            continue
        is_review_path = any(k in rel for k in REVIEW_PATH)
        in_test = False
        license_until = -1
        for i, line in enumerate(lines, 1):
            if "#[cfg(test)]" in line or "#[test]" in line:
                in_test = True
            if "Copyright" in line or "@license" in line or "THE SOFTWARE IS PROVIDED" in line:
                license_until = i + 40  # third-party license header block
            if any(k in line for k in ALLOW_LINE):
                continue
            # REVIEW (confirm synthetic/public), never silent-pass:
            # Rust test modules, assert lines, copyright headers,
            # official .gov.tw public contacts, example-data helpers.
            review_line = (i <= license_until or in_test or "assert" in line or "Copyright" in line
                           or ".gov.tw" in line or "ex_item(" in line
                           or "@author" in line or "(c)" in line
                           or __import__("re").match(r"\s*\*\s+\d{4}", line))
            kinds = []
            if any(tw_id_ok(m) for m in ID_RE.findall(line)):
                kinds.append("tw-national-id")
            if MOBILE_RE.search(line):
                kinds.append("tw-mobile")
            if EMAIL_RE.search(line):
                kinds.append("email")
            if any(luhn_ok(m) for m in CARD_RE.findall(line)) and not any(
                    k in line for k in ('"lat"', '"lng"', '"lon"', '"latitude"', '"longitude"')):
                kinds.append("payment-card")  # coordinates are not cards
            for kind in kinds:
                item = {"file": rel, "line": i, "type": kind}
                (review if (is_review_path or review_line) else findings).append(item)
    return findings, review

def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    root = os.path.abspath(args[0] if args else ".")
    findings, review = scan(root)
    if "--json" in sys.argv:
        print(json.dumps({"repo": os.path.basename(root), "spec": "hh-pii-v1",
                          "findings": findings, "review": review},
                         ensure_ascii=False, indent=1))
    else:
        for it in findings:
            print(f"  FAIL pii {it['file']}:{it['line']} {it['type']} (value not printed)")
        for it in review:
            print(f"  REVIEW pii {it['file']}:{it['line']} {it['type']} (test/example path; confirm synthetic)")
        print(f"== {os.path.basename(root)} hh-pii-v1: findings {len(findings)}, review {len(review)}")
        if findings:
            print("  -> remove/mask the data; if synthetic, label it and move to a fixture path")
    return 1 if findings else 0

if __name__ == "__main__":
    sys.exit(main())
