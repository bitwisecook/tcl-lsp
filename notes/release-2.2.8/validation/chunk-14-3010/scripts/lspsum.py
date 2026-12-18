import json,sys,glob
for f in sorted(glob.glob(sys.argv[1])):
    d=json.load(open(f)); r=d['result']
    print(f.split('/')[-1], r['publish'], r['count'], [(x.get('code'),x.get('line0',x.get('line')),x.get('severity')) for x in r['diagnostics']])
