#!/usr/bin/env python3
"""基準と候補の条件別JSONを問題ごとに比べ、失った段階、得た段階、食い違いを出す。"""
import json,sys,os
out=sys.argv[1]; base=sys.argv[2]; cands=sys.argv[3].split(','); conds=sys.argv[4].split(',')
def load(t,c):
    p=f'{out}/{t}-cond-{c}.json'
    if not os.path.exists(p): return None
    d={}
    for r in json.load(open(p))['records']:
        d[(r['id'],r.get('hash_mib'))]=r
    return d
def stage(r):
    s=r['stats']; sh=r.get('shortest') or {}; ck=r.get('cook') or {}
    return dict(verified=s['verified'] if s['verified'] in('mate','nomate') else None,
        exact=sh.get('plies') if sh.get('status')=='exact' else None,
        line=(sh.get('line')=='restored') or None,
        cook=ck.get('status') if ck.get('status') in('none','found') else None,
        upper=sh.get('plies') if sh.get('status')=='upper_bound' else None)
for c in conds:
    b=load(base,c)
    for t in cands:
        x=load(t,c)
        if b is None or x is None: print(c,t,'missing'); continue
        lost=[];gain=[];conf=[];ident=0
        for k in b:
            sb,sx=stage(b[k]),stage(x[k])
            if b[k]['stats']['visits']==x[k]['stats']['visits'] and b[k]['moves']==x[k]['moves'] and b[k]['stats']['nodes']==x[k]['stats']['nodes']: ident+=1
            for f in ('verified','exact','line','cook'):
                if sb[f] is not None and sx[f] is None: lost.append((k[0],f))
                if sb[f] is None and sx[f] is not None: gain.append((k[0],f))
            for f in ('verified','exact'):
                if sb[f] is not None and sx[f] is not None and sb[f]!=sx[f]: conf.append((k[0],f,sb[f],sx[f]))
            if sb['cook'] and sx['cook'] and sb['cook']!=sx['cook'] and b[k]['moves']==x[k]['moves']: conf.append((k[0],'cook'))
            if sb['upper'] and sx['upper'] and sb['upper']!=sx['upper']: gain.append((k[0],f"upper {sb['upper']}->{sx['upper']}"))
        bad=sum(1 for r in x.values() if r.get('error') or r['stats']['contradictions'] or (r['moves'] and not r.get('replay_verified')) or r.get('trailing_escape_violation'))
        print(f"{c:5} {t:11} n={len(b)} identical={ident} lost={lost} gain={gain} conflict={conf} bad={bad} visits {sum(r['stats']['visits'] for r in b.values())} -> {sum(r['stats']['visits'] for r in x.values())}")
