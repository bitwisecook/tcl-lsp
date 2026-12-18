import json,sys,os,collections
RAW=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','raw','corpus')
def key(d): return (d['line'],d['column'],d['code'],d['message'])
res={}
for sub in sys.argv[1:]:
    try: b=json.load(open(f'{RAW}/pf-base-{sub}.json')); f=json.load(open(f'{RAW}/pf-fixed-{sub}.json'))
    except Exception as e: print(sub,'missing'); continue
    bb={x['file']:x for x in b['files']}; ff={x['file']:x for x in f['files']}
    tot=collections.Counter(); nd=0; to=[]; walls=[]
    for fn in sorted(bb):
        x,y=bb[fn],ff[fn]
        if x['timeout'] or y['timeout']: to.append((fn,x['timeout'],y['timeout'],x['wall'],y['wall']))
        walls.append((y['wall']-x['wall'],fn,x['wall'],y['wall']))
        if x['diags'] is None or y['diags'] is None: continue
        sb={key(d) for d in x['diags']}; sf={key(d) for d in y['diags']}
        if sb!=sf:
            nd+=1
            for k in sf-sb: tot[('new',k[2])]+=1; res.setdefault(sub,{}).setdefault(fn,{'new':[],'gone':[]})['new'].append(k)
            for k in sb-sf: tot[('gone',k[2])]+=1; res.setdefault(sub,{}).setdefault(fn,{'new':[],'gone':[]})['gone'].append(k)
    nb=sum(len(x['diags'] or []) for x in bb.values()); nf=sum(len(x['diags'] or []) for x in ff.values())
    print(sub,'files',len(bb),'diags base',nb,'fixed',nf,'files-with-diff',nd,'timeouts',[(t[0],t[1],t[2]) for t in to],'cpu(s) base',b['cpu_user']+b['cpu_sys'],'fixed',f['cpu_user']+f['cpu_sys'])
    print('   ',dict(sorted(tot.items())))
json.dump(res,open(f'{RAW}/pf-diff.json','w'),indent=1)
