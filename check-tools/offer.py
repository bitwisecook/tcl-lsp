"""offer: which "Extract selection into proc" and "Inline proc" a build offers in real files. python3 offer.py SERVER OUT.json FILELIST; CMP=1 python3 offer.py NEW.json OLD.json"""
import sys,os,re,json,random,pathlib,time,collections
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe')
if os.environ.get('CMP'):
    n,o=[json.load(open(x)) for x in sys.argv[1:3]];k=set(n)&set(o);print('places',len(k),'missing',len(set(n)^set(o)))
    for t in('Extract selection into proc','Inline proc'):
        st=lambda d,x:d[x].get(t,['absent'])
        c=collections.Counter((st(o,x)[0],st(n,x)[0]) for x in k);print(t,{f'{a} -> {b}':v for (a,b),v in c.most_common()})
        ch=sorted(x for x in k if st(o,x)!=st(n,x));print('  changed',len(ch),collections.Counter((st(n,x)+[''])[1][:110] for x in ch if st(n,x)[0]!='offered').most_common(8))
        for x in ch[:int(os.environ.get('SHOW',12))]:print('    ',x,st(o,x),'->',st(n,x))
    sys.exit()
import tcl_probe as T
srv,out,L=sys.argv[1:4];F=sorted(open(L).read().split());D={};t0=time.time();M=int(os.environ.get('MAX',30))
for f in F:
    t=open(f,encoding='utf-8',errors='replace').read()
    if len(t)>250000 or re.search(r'[^\x00-\x7f]',t):continue
    R=random.Random(f);ls=t.split('\n');E=[];I=[];depth=[]
    for i,l in enumerate(ls):
        ind=len(l)-len(l.lstrip())
        if l.strip():
            while depth and ind<=depth[-1]:depth.pop()
            if depth and not re.match(r'\s*(#|\}|proc |method |namespace )',l) and not l.rstrip().endswith('{') and not l.rstrip().endswith('\\'):
                j=i+R.choice([0,0,1,2]);E.append((i,ind,min(j,len(ls)-1)))
            if re.match(r'\s*(foreach|for|while)\b.*\{\s*$',l):depth.append(ind)
    pr={m[1].split('::')[-1] for m in re.finditer(r'^\s*proc\s+(\S+)',t,re.M)}
    for m in re.finditer(r'(?:^|[\[;{])[ \t]*((?:::)?[\w:]+)',t,re.M):
        if m[1].split('::')[-1] in pr:
            n=t.count('\n',0,m.start(1));I.append((n,m.start(1)-t.rfind('\n',0,m.start(1))-1))
    E=R.sample(E,min(M,len(E)));I=R.sample(I,min(M,len(I)))
    if not E and not I:continue
    root=pathlib.Path('/tmp/r/offer-'+pathlib.Path(out).stem);root.mkdir(exist_ok=True);p=root/'m.tcl';p.write_text(t)
    try:
        with T.LspSession(root,pathlib.Path(srv),90) as s:
            u=s.open(p,'tcl8.6')
            for kind,a,b in [('E',{'line':i,'character':c},{'line':j,'character':len(ls[j])}) for i,c,j in E]+[('I',{'line':i,'character':c},)*1+({'line':i,'character':c},) for i,c in I]:
                r=s.request('textDocument/codeAction',{'textDocument':{'uri':u},'range':{'start':a,'end':b},'context':{'diagnostics':[]}}) or [];w={}
                for x in r:
                    k='Inline proc' if x['title'].startswith('Inline proc') else x['title']
                    if k in('Inline proc','Extract selection into proc'):w[k]=['refused',x['disabled']['reason'][:200]] if 'disabled' in x else ['offered']
                D[f"{f}:{kind}:{a['line']+1}:{a['character']}-{b['line']+1}"]=w
    except Exception as e:print('EXC',f,repr(e)[:150],flush=True)
json.dump(D,open(out,'w'));print(len(D),'places',round(time.time()-t0),'s')
