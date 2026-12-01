
import json, re, pathlib, subprocess, sys, time
ROOT = pathlib.Path('/var/tmp/minase-mut')
SRC = ROOT/'crates/minase-core/src'
M = json.load(open('/var/tmp/mutants.json'))
only = set(sys.argv[1:])
out = open('/var/tmp/mutants-results.jsonl','a')
def measuring():
    r = subprocess.run(['pgrep','-af','selfplay generate|minase (match run|spsa)|match_runner|spsa_runner'],capture_output=True,text=True)
    return bool(r.stdout.strip())
for mid,code,f,pat,rep,desc in M:
    if only and mid not in only: continue
    path = SRC/f; orig = path.read_text()
    new,n = re.subn(pat,rep,orig,flags=re.M); assert n==1, mid
    jobs = '1' if measuring() else '8'
    try:
        path.write_text(new)
        t=time.time()
        env = dict(**__import__('os').environ, CARGO_BUILD_JOBS=jobs, RUST_TEST_THREADS=jobs)
        try:
            p = subprocess.run(['nice','-n','19','cargo','test','-p','minase-core','--lib','--tests','--no-fail-fast'],
                cwd=ROOT, env=env, capture_output=True, text=True, timeout=900)
            log = p.stdout + p.stderr
            if 'error[' in log or 'error: could not compile' in log:
                status='compile_error'; failed=[l for l in log.splitlines() if l.startswith('error')][:5]
            else:
                failed = sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED', log, flags=re.M)))
                status = 'killed' if failed or p.returncode!=0 else 'survived'
        except subprocess.TimeoutExpired:
            status='timeout'; failed=[]
    finally:
        path.write_text(orig)
    rec = dict(id=mid, code=code, desc=desc, status=status, failed=failed, secs=round(time.time()-t), jobs=jobs)
    out.write(json.dumps(rec, ensure_ascii=False)+'\n'); out.flush()
    print(f"{mid} {status} {len(failed)} {rec['secs']}s", flush=True)
print('ALL DONE', flush=True)
