#!/usr/bin/env python3
"""交互測定のJSONから、回ごとの時間と最大常駐メモリだけをCSVへ抜き出す。使い方: alt_csv.py OUT.csv IN.json..."""
import csv, json, os, sys
w = csv.writer(open(sys.argv[1], 'w', newline=''))
w.writerow(['file', 'condition', 'base_sha256', 'candidate_sha256', 'side', 'round', 'elapsed_us', 'max_rss_kib'])
for f in sys.argv[2:]:
    d = json.load(open(f))
    if not isinstance(d.get('rounds'), dict):
        continue
    for side in ('base', 'candidate'):
        for r in d['rounds'][side]:
            w.writerow([os.path.basename(f), d['condition'], d['sha256']['base'], d['sha256']['candidate'], side, r['round'], r['elapsed_us'], r['max_rss_kib']])
