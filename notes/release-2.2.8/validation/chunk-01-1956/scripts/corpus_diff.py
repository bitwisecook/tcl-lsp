#!/usr/bin/env python3
import json,sys,os,collections
RAW=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','raw','corpus')
def load(b,sub):
    p=f'{RAW}/{b}-{sub}.json'
    try: j=json.load(open(p))
    except Exception: return None
    return {os.path.basename(x['file']):x['diagnostics'] for x in j}
def key(d): return (d['range']['start']['line'] if 'range' in d else d.get('line'), d['range']['start']['character'] if 'range' in d else d.get('column'), d['code'], d['message'])
out={}
for sub in sys.argv[1:]:
    b,f=load('base',sub),load('fixed',sub)
    if b is None or f is None: print(sub,'missing'); continue
    tot=collections.Counter(); files=0
    for fn in sorted(set(b)|set(f)):
        sb={json.dumps(key(d)) for d in b.get(fn,[])}; sf={json.dumps(key(d)) for d in f.get(fn,[])}
        new=sf-sb; gone=sb-sf
        if new or gone:
            files+=1
            for k in new: tot[('new',json.loads(k)[2])]+=1
            for k in gone: tot[('gone',json.loads(k)[2])]+=1
            out.setdefault(sub,{})[fn]={'new':sorted(json.loads(k) for k in new),'gone':sorted(json.loads(k) for k in gone)}
    print(sub,'files base',len(b),'fixed',len(f),'diags base',sum(map(len,b.values())),'fixed',sum(map(len,f.values())),'files-with-diff',files)
    print('   ',dict(sorted(tot.items())))
json.dump(out,open(f'{RAW}/diff.json','w'),indent=1)
