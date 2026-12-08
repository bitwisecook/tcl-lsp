import json,sys,glob,os,collections
a,b=sys.argv[1:3]
def load(p):
    try: d=json.load(open(p))
    except Exception: return None
    out=collections.Counter()
    files=d if isinstance(d,list) else d.get('files',d.get('results',[d]))
    def walk(x):
        if isinstance(x,dict):
            if 'code' in x and ('line' in x or 'range' in x or 'start' in x):
                r=x.get('range') or x.get('start') or {}
                out[(x['code'],json.dumps(x.get('line',r),sort_keys=True),x.get('message',''))]+=1
            else:
                for v in x.values(): walk(v)
        elif isinstance(x,list):
            for v in x: walk(v)
    walk(d); return out
tot=collections.Counter()
for p in sorted(glob.glob(a+'/*.json')):
    q=b+'/'+os.path.basename(p)
    x,y=load(p),load(q)
    if x is None or y is None:
        if (x is None)!=(y is None): print('PARSE-DIFF',os.path.basename(p))
        continue
    if x!=y:
        for k in (x-y): print('-',os.path.basename(p),*k); tot['-'+k[0]]+=1
        for k in (y-x): print('+',os.path.basename(p),*k); tot['+'+k[0]]+=1
print(dict(tot))
