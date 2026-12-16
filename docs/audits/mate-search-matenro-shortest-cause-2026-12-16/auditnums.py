import sys,re
for path in sys.argv[1:]:
    rows=[]
    for line in open(path):
        if 'mss-diag' in line:
            rows.append(dict(t.split('=',1) for t in line.split()[1:] if '=' in t))
        if 'mate-stage' in line and ('exists' in line or 'plies=3257' in line or 'plies=2401' in line): print(' ', line.strip()[11:110])
        if 'mate-stats' in line: print(' ', line.strip()[11:330])
    print('##', path, 'rows', len(rows), 'limits', sorted(set(int(r['limit']) for r in rows))[:3], '...')
    lim=min(int(r['limit']) for r in rows)
    rr=[r for r in rows if int(r['limit'])==lim]
    T=lambda k: sum(int(r.get(k,0)) for r in rr)
    e=T('exp')
    print(' limit',lim,'first visits',rr[0]['visits'],'q_visits last',rr[-1]['q_visits'],'exp',e)
    print(' same',T('exp_line_same'),'shift',T('exp_line_shift'),'later',T('shift_later'),'earlier',T('shift_earlier'),'off',T('exp_off'), 'offshare', T('exp_off')/e)
    print(' per-interval same min/max', min(int(r['exp_line_same']) for r in rr[:-1]), max(int(r['exp_line_same']) for r in rr), 'shift', min(int(r['exp_line_shift']) for r in rr[:-1]), max(int(r['exp_line_shift']) for r in rr))
    for k in ('work_evict','work_evict_same','work_evict_setfull','rep_dropped','rep_resolved','drop_to_line','drop_line_nodes','uncond','proofs','cutoff_lb','solved_fail'):
        v=[int(r.get(k,0)) for r in rr[:-1]] or [0]
        print(f'  {k}: total {T(k)} ({T(k)/e:.4f}) per10M min {min(v)} max {max(v)}')
    if T('work_evict'): print('  same/evict',T('work_evict_same')/T('work_evict'),'setfull/evict',T('work_evict_setfull')/T('work_evict'))
    span=[0,0,0,0]
    for r in rr:
        for i,x in enumerate(r['drop_span_hist'].split('/')): span[i]+=int(x)
    print('  drop_span',span,[round(x/sum(span),4) for x in span])
    print('  line_lb seq', sorted(set((r['line_lb'],r['line_lb_min_i']) for r in rr)))
    top=[t.split(':') for t in rr[-1]['off_branch_top'].split('/')]
    s=sum(int(c) for _,c in top)
    print('  top', [(int(d)+1,int(c)) for d,c in top], 'sum', s, 'share', s/T('exp_off'))
    if 'distinct_cum' in rr[-1]:
        print('  distinct cum', rr[-1]['distinct_cum'], 'int', [r['distinct_int'] for r in rr], 'pair', [r['distinct_pair_int'] for r in rr])
