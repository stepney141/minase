import sys, re, collections
sys.path.insert(0, sys.argv[1])
import profile_phase0 as p
from pathlib import Path
eng=str(Path(sys.argv[2]).resolve())
for case in sys.argv[3:]:
    samples=p.load_samples(Path('perf-raw')/f'{case}.perf.data')
    sites=collections.Counter(); n=len(samples)
    for tid,stack in samples:
        if not stack or not re.search(r'mi_|malloc|free|realloc', stack[0][0]): continue
        for sym,dso,off in stack[1:]:
            if 'minase::search::mate::verifier' in sym:
                sites[off-1]+=1; break
    inl=p.symbolize_offsets(eng,set(sites))
    agg=collections.Counter()
    for off,c in sites.items():
        names=inl.get(off,())
        key=' <- '.join(re.sub(r'minase::search::mate::|minase_core::|core::|alloc::','',x)[:60] for x in names[:4])
        agg[key]+=c
    print(case,n)
    for k,c in agg.most_common(8): print(f'  {100*c/n:.2f}%  {k}')
