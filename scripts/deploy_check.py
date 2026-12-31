#!/usr/bin/env python3
"""hh-spec-v2 deploy check: prevents 'source new, binary old' misses.
Stdlib only. Usage: deploy_check.py [repo] [--url http://127.0.0.1:PORT] [--bin PATH]
Checks: release binary exists and is newer than src/ + Cargo.toml (freshness),
optional health endpoint returns 200 (timeout 5s), CPU temp <90C if readable
(unreadable = cannot_judge, never assumed cool). Exit 1 on FAIL."""
import os,sys,glob,urllib.request
args=[a for a in sys.argv[1:] if not a.startswith('--')]
root=os.path.abspath(args[0] if args else '.')
url=sys.argv[sys.argv.index('--url')+1] if '--url' in sys.argv else None
binp=sys.argv[sys.argv.index('--bin')+1] if '--bin' in sys.argv else None
fails=0
def say(m,ok=True):
 global fails; print(('PASS ' if ok else 'FAIL ')+m); fails+=0 if ok else 1
bins=[binp] if binp else [b for b in glob.glob(root+'/target/release/*') if os.path.isfile(b) and os.access(b,os.X_OK) and '.' not in os.path.basename(b)]
srcs=[f for f in glob.glob(root+'/src/**/*',recursive=True)+[root+'/Cargo.toml'] if os.path.isfile(f)]
if bins and srcs:
 newest_bin=max(os.path.getmtime(b) for b in bins); newest_src=max(os.path.getmtime(f) for f in srcs)
 say(f'binary freshness bin={newest_bin:.0f} src={newest_src:.0f}', newest_bin>=newest_src)
elif bins: say('binary exists (no src to compare)')
else: print('WARN no release binary found (static/docs repo or not built)')
if url:
 try:
  with urllib.request.urlopen(url,timeout=5) as resp: say(f'health {url} -> {resp.status}',resp.status==200)
 except Exception as e: say(f'health {url} -> {e}',False)
temps=[]
for d in glob.glob('/sys/class/hwmon/hwmon*'):
 try:
  name=open(d+'/name').read().strip()
  if name in ('coretemp','thinkpad','acpitz'): temps.append(int(open(d+'/temp1_input').read())/1000)
 except Exception: pass
if temps: say(f'cpu temp {max(temps):.0f}C < 90C',max(temps)<90)
else: print('WARN cpu temp cannot_judge (unreadable, not assumed cool)')
sys.exit(1 if fails else 0)
