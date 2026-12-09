import json, re, subprocess, sys
from functools import cache

def git(*args):
    return subprocess.check_output(['git', *args], text=True).strip()

@cache
def ancestors(c):
    return set(git('rev-list', c).splitlines())

def measure(s, e):
    parts = git('log', '--topo-order', '--reverse', '--format=%H%x00%P%x00%s%x00%b%x00', e).strip('\n').split('\0')
    rows = [(parts[i].strip(), parts[i+1].split(), parts[i+2], parts[i+3]) for i in range(0,len(parts)-1,4)]
    target = ancestors(e) - ancestors(s)
    parents = {c:p for c,p,_,_ in rows}
    changed = {}; aliases = {}; unknown = {}; corrections = []; invalid = []
    for c,p,subject,body in rows:
        if len(p) == 1:
            m = re.fullmatch(r'(feat|fix|perf|refactor|test|docs|build|ci|chore|revert)(?:\([^()]+\)!?|!(?:\([^()]+\))?)?: \S.*', subject)
            kind = m[1] if m else None
            if kind == 'revert':
                lines = [x for x in body.splitlines() if x.startswith('This reverts commit')]
                m = re.fullmatch(r'This reverts commit ([0-9a-f]{40})\.', lines[0]) if len(lines)==1 else None
                if m and m[1] in ancestors(p[0]):
                    if len(parents[m[1]]) == 1: aliases[c] = m[1]
                    else: changed[c] = True
                else: unknown[c] = subject
            elif kind: changed[c] = kind in ('feat','fix')
            else: unknown[c] = subject
        for line in body.splitlines():
            if line.startswith('Changes-search-results:'):
                corrections.append((c,line))
    @cache
    def original(c):
        return original(aliases[c]) if c in aliases else changed.get(c, True)
    corrected = set()
    for c,line in corrections:
        m = re.fullmatch(r'Changes-search-results: ([0-9a-f]{40})',line)
        if m and m[1] != c and m[1] in ancestors(c) and len(parents[m[1]])==1 and not original(m[1]): corrected.add(m[1])
        else: invalid.append([c,line])
    state = {}; edges = {}; neighbors = {c:set() for c in target}
    for c,p,_,_ in rows:
        if not p and c in target or len(p)>2: raise ValueError((c,p))
        if len(p)==2:
            invariant = [x for x,y in (p,p[::-1]) if not any(state[z] for z in ancestors(y)-ancestors(x))]
            state[c] = not invariant
        else:
            state[c] = c in corrected or (state[aliases[c]] if c in aliases else changed.get(c, True))
            invariant = [] if state[c] else p
        if c in target:
            edges[c] = invariant
            for x in invariant:
                neighbors[c].add(x); neighbors.setdefault(x,set()).add(c)
    groups = []; endpoints = set()
    while neighbors:
        stack = [min(neighbors)]; members = set()
        while stack:
            c = stack.pop(); members.add(c); stack.extend(neighbors.pop(c,set())-members)
        start = sorted(c for c in members if not edges.get(c)); internal = {p for c in members for p in edges.get(c,[])}
        end = sorted(members-internal)
        if len(members)>1: endpoints.update(start+end)
        groups.append(dict(members=sorted(members),start=start,end=end,edges={c:edges[c] for c in sorted(members) if edges.get(c)}))
    inputs = {}; reps = {}
    for c in sorted(endpoints):
        # All members of the measured workspace live in crates/.
        signature = tuple(git('ls-tree', '-r', c, '--', 'crates/', 'Cargo.toml', 'Cargo.lock', '.cargo/config.toml').splitlines())
        reps[c] = inputs.setdefault(signature,c)
    return dict(start=s,end=e,target_count=len(target),unknown_in_target={c:unknown[c] for c in sorted(target&unknown.keys())},unknown_outside_target={c:unknown[c] for c in sorted(unknown.keys()-target)},invalid=invalid, groups=groups, endpoints=reps, builds=list(inputs.values()))

ranges = {}
for name,s,e in zip(sys.argv[1::3],sys.argv[2::3],sys.argv[3::3],strict=True):
    ranges[name] = measure(git('rev-parse',s),git('rev-parse',e))
print(json.dumps(ranges,ensure_ascii=False,indent=2))
