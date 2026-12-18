import json,sys,glob,os,collections
D=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
res={}
for b in ('rc','rc5'):
  for v in ('8.4','8.5','8.6','9.0','9.1'):
    try: j=json.load(open(f'{D}/raw/p1_{b}_{v}.json'))
    except Exception as e: print('bad',b,v,e); continue
    for f in j:
      n=os.path.basename(f['file'])[:-4]
      res.setdefault(n,{}).setdefault(b,{})[v]=sorted((d['code'],d['line'],d['column']) for d in f['diagnostics'])
for n in sorted(res):
  row=[]
  for b in ('rc','rc5'):
    s=set(str(x) for x in res[n].get(b,{}).values())
    row.append('/'.join(sorted(s)) if len(s)==1 else 'VARIES '+str(res[n].get(b)))
  print(f'{n:24} base={row[0]}  fixed={row[1]}')
