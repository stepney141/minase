#!/usr/bin/env python3
"""条件Sと同じ手順で1回解き、常駐メモリの推移を表示する（下調べ用）。"""
import json, subprocess, sys, time, threading
engine, core = sys.argv[1], sys.argv[2]
sfen = json.load(open('/tmp/mss/data/matenro.json'))['sfen']
p = subprocess.Popen(['taskset','-c',core,engine,'--protocol','usi'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
def rss():
    for line in open(f'/proc/{p.pid}/status'):
        if line.startswith(('VmRSS','VmHWM')): yield line.split()[1]
def send(s): p.stdin.write(s+'\n'); p.stdin.flush()
def until(prefix):
    while True:
        l = p.stdout.readline().rstrip()
        if l == prefix or l.startswith(prefix+' '): return l
send('usi'); until('usiok')
send('setoption name RuleSet value JCSA')
send('setoption name EvalFile value /mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin')
send('isready'); until('readyok'); print('after isready', list(rss()))
send('usinewgame'); send(f'position sfen {sfen}')
done = threading.Event()
def sampler():
    t0 = time.time(); last = None
    while not done.is_set():
        cur = list(rss())
        if cur != last and (last is None or abs(int(cur[1]) - int(last[1])) > 20000):
            print(f'{time.time()-t0:6.2f}s rss/hwm KiB', cur, flush=True); last = cur
        time.sleep(0.02)
threading.Thread(target=sampler, daemon=True).start()
send('go mate 60000'); until('checkmate'); done.set(); print('end', list(rss()))
send('quit'); p.wait()
