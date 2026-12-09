import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).parent
CASES = '5 7 10 12 16 m1 m800b1 m800b256'.split()

def read(run, case):
    p = ROOT / f'{run}-results' / f'{case}.out'
    lines = p.read_text().splitlines()
    assert lines.count('info string end') == 1 and lines[-1] == 'info string end', p
    assert not any(x.startswith('info string error:') for x in lines), p
    return lines

def normalized(run, case):
    lines = read(run, case)
    if case.startswith('m'):
        positions = [idx for idx,x in enumerate(lines) if x.startswith('info string position ')]
        summaries = [idx for idx,x in enumerate(lines) if x.startswith('info string summary ')]
        assert len(positions)==15 and summaries==[len(lines)-2]
        for a,b in zip(positions,positions[1:]+summaries):
            assert lines[a+1].startswith('info string movestats root ')
            assert b>a+2 and all(x.startswith('info string movestats move ') for x in lines[a+2:b])
        return [re.sub(r' (?:elapsed-ms|sps|tree-bytes) \d+', '', x) for x in lines]
    assert lines.count('readyok')==1
    sha = (ROOT / f'{run}-results/network.sha256').read_text().split()[0]
    assert lines.count(f'info string network_sha256 {sha}')==1
    rows = [dict(re.findall(r'(\w+)=([^ ]+)',x)) for x in lines if x.startswith('info string position=')]
    assert rows and len({x['position'] for x in rows})==len(rows)
    assert all({'position','depth','nodes','best','score','elapsed'} <= x.keys() for x in rows)
    summaries = [dict(re.findall(r'(\w+)=([^ ]+)',x)) for x in lines if x.startswith('info string summary:')]
    assert len(summaries)==1 and int(summaries[0]['positions'])==len(rows)
    assert int(summaries[0]['nodes'])==sum(int(x['nodes']) for x in rows)
    return [re.sub(r' (?:elapsed|nps)=[^ ]+', '', x) for x in lines if not x.startswith(('info string accumulators:', 'info string stats:'))]

for case in CASES:
    orig = normalized('A',case)
    for run in ('B','C'):
        assert orig==normalized(run,case), (run,case)
    if not case.startswith('m'):
        assert orig==normalized('D',case), ('D',case)
    fields = r'((?:elapsed-ms|sps|tree-bytes)) (\d+)' if case.startswith('m') else r'((?:elapsed|nps|accumulator_updates|refresh_fraction))=([\d.]+)'
    old, new = (re.findall(fields,'\n'.join(read(run,case))) for run in ('A','C'))
    assert [k for k,v in old]==[k for k,v in new]
    changes = Counter(k for (k,v),(_,w) in zip(old,new) if v!=w)
    assert changes.keys() >= ({'elapsed-ms','sps','tree-bytes'} if case.startswith('m') else {'elapsed','nps','accumulator_updates'})
    print(case,'A=B=C'+('=D' if not case.startswith('m') else ''),dict(changes))
