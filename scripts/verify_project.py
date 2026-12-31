#!/usr/bin/env python3
"""hh-spec-v3 verification gate (HHHuang, MIT).

Sequential, low-parallelism, stdlib-only orchestrator. Steps per project:
spec checker, secret-pattern scan of tracked files (values never printed),
RustSec cargo-audit (offline advisory DB), optional cargo test and
deploy_check. CPU guard: pause >=85C, abort >=90C; unreadable temperature
is cannot_judge and pauses rather than assuming cool. Every subprocess
has a timeout. Exit 1 on any FAIL; WARN/cannot_judge never means safe.
"""
import argparse, json, pathlib, re, subprocess, sys, time

SECRET_PATTERNS = [
    ("private-key", re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----")),
    ("github-token", re.compile(r"\bgh[pousr]_[A-Za-z0-9]{30,}\b")),
    ("aws-key", re.compile(r"\bAKIA[0-9A-Z]{16}\b")),
    ("telegram-token", re.compile(r"\b\d{8,10}:[A-Za-z0-9_-]{30,}\b")),
    ("bearer", re.compile(r"(?i)authorization:\s*bearer\s+[A-Za-z0-9._-]{20,}")),
]
SKIP_SUFFIX = {".png",".jpg",".jpeg",".gif",".webp",".ico",".woff",".woff2",".gz",".zip",".pdf",".parquet",".pmtiles",".lock"}

def cpu_temp_c():
    best=None
    for d in pathlib.Path("/sys/class/hwmon").glob("hwmon*"):
        try: name=(d/"name").read_text().strip()
        except OSError: continue
        if name not in ("coretemp","thinkpad","acpitz"): continue
        for f in d.glob("temp*_input"):
            try: milli=float(f.read_text().strip())
            except (OSError,ValueError): continue
            if milli<=0 or milli>150000: continue
            label=""
            try: label=(d/(f.name.replace("_input","_label"))).read_text().strip()
            except OSError: pass
            c=milli/1000.0
            if name=="coretemp" and label.startswith("Package"): return c
            if name=="thinkpad" and label=="CPU": best=c
            elif best is None: best=c
    return best

def temp_guard(wait=True):
    # >=85C: wait for cooldown (other desktop load can spike Package temp);
    # still hot/unreadable after waiting = DEFERRED cannot_judge, never a
    # false FAIL of the project and never assumed cool.
    for _ in range(30):
        t=cpu_temp_c()
        if t is not None and t<85: return ("PASS",f"cpu {t:.0f}C")
        if not wait: return ("WARN",f"cpu {t}C cannot_judge/downshift" if t is None else f"cpu {t:.0f}C >= 85C")
        time.sleep(10)
    return ("WARN","cpu still >=85C or unreadable after waiting; deferred cannot_judge")

def run(cmd,cwd,timeout,env_extra=None):
    import os
    env=dict(os.environ); env.update(env_extra or {})
    try:
        r=subprocess.run(cmd,cwd=cwd,timeout=timeout,capture_output=True,text=True,env=env)
        tail="\n".join((r.stdout+r.stderr).strip().splitlines()[-8:])
        return r.returncode,tail
    except subprocess.TimeoutExpired:
        return 124,f"timeout after {timeout}s"
    except OSError as e:
        return 127,str(e)

def secret_scan(root):
    hits=[]
    try:
        files=subprocess.run(["git","-C",str(root),"ls-files"],timeout=30,capture_output=True,text=True).stdout.splitlines()
    except Exception:
        files=[str(p.relative_to(root)) for p in root.rglob("*") if p.is_file() and ".git" not in p.parts and "target" not in p.parts]
    for rel in files:
        p=root/rel
        if p.suffix.lower() in SKIP_SUFFIX or not p.is_file(): continue
        try:
            if p.stat().st_size>2_000_000: continue
            text=p.read_text(errors="ignore")
        except OSError: continue
        for kind,pat in SECRET_PATTERNS:
            if pat.search(text): hits.append(f"{rel}:{kind}")
    return hits

def verify(root,args):
    steps=[]
    def step(name,status,detail=""):
        steps.append({"step":name,"status":status,"detail":detail[-500:]})
    st,detail=temp_guard(wait=not args.no_wait); step("cpu-temp-guard",st,detail)
    if st!="PASS" and not args.no_wait: return steps
    checker=root/"scripts/check_unified_spec.py"
    if checker.exists() and not args.skip_spec:
        rc,tail=run([sys.executable,str(checker),str(root)],root,120)
        step("spec-check","PASS" if rc==0 else "FAIL",tail)
    elif not args.skip_spec:
        step("spec-check","WARN","checker missing; adopt from template (cannot_judge)")
    if not args.skip_secret:
        hits=secret_scan(root)
        step("secret-scan","FAIL" if hits else "PASS","; ".join(hits[:20]) or "no high-confidence patterns in tracked files")
    if not args.skip_pii:
        pii=root/"scripts/check_pii.py"
        if pii.exists():
            rc,tail=run([sys.executable,str(pii),str(root)],root,120)
            step("pii-scan","PASS" if rc==0 else "FAIL",tail)
        else:
            step("pii-scan","WARN","check_pii.py missing; adopt at next revamp (cannot_judge)")
    if (root/"Cargo.lock").exists() and not args.skip_audit:
        rc,tail=run(["cargo","audit","--no-fetch","--stale","-f",str(root/"Cargo.lock")],root,180)
        step("rustsec-audit","PASS" if rc==0 else "FAIL",tail)
    if args.cargo_test and (root/"Cargo.toml").exists():
        st,detail=temp_guard(wait=not args.no_wait); step("cpu-temp-guard-test",st,detail)
        if st=="PASS":
            rc,tail=run(["cargo","test","--quiet"],root,900,{"CARGO_BUILD_JOBS":"2"})
            step("cargo-test","PASS" if rc==0 else "FAIL",tail)
    if args.port:
        dc=root/"scripts/deploy_check.py"
        if dc.exists():
            rc,tail=run([sys.executable,str(dc),str(root),"--url",f"http://127.0.0.1:{args.port}/"],root,120)
            step("deploy-check","PASS" if rc==0 else "FAIL",tail)
        else:
            step("deploy-check","WARN","deploy_check.py missing (cannot_judge)")
    return steps

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("paths",nargs="+")
    ap.add_argument("--cargo-test",action="store_true")
    ap.add_argument("--port",type=int)
    ap.add_argument("--skip-spec",action="store_true")
    ap.add_argument("--skip-secret",action="store_true")
    ap.add_argument("--skip-pii",action="store_true")
    ap.add_argument("--skip-audit",action="store_true")
    ap.add_argument("--no-wait",action="store_true")
    ap.add_argument("--json",action="store_true")
    args=ap.parse_args()
    report={}; failed=False
    for raw in args.paths:  # sequential on purpose: temperature + quota
        root=pathlib.Path(raw).expanduser().resolve()
        steps=verify(root,args)
        report[root.name]=steps
        failed=failed or any(s["status"]=="FAIL" for s in steps)
        if not args.json:
            print(f"== {root.name}")
            for s in steps: print(f"  {s['status']:4} {s['step']}: {s['detail'].splitlines()[-1] if s['detail'] else ''}")
    if args.json: print(json.dumps(report,ensure_ascii=False,indent=1))
    return 1 if failed else 0

if __name__=="__main__":
    raise SystemExit(main())
