import json,re,collections,subprocess
em=json.load(open('errmap.json'))
c=collections.Counter(); files=collections.defaultdict(set)
for f,r in em.items():
    for t,d in r['broken'].items():
        ids=set()
        for x in d['errs']:
            for m in re.finditer(r"`([A-Za-z_]\w*)`",x): ids.add(m.group(1))
        for i in ids: c[i]+=1; files[i].add(f.split('unit_p07/')[1])
    for h,errs in r['badhelpers'].items():
        for x in errs:
            for m in re.finditer(r"`([A-Za-z_]\w*)`",x): c[m.group(1)]+=1; files[m.group(1)].add(f.split('unit_p07/')[1])
for i,n in c.most_common():
    g=subprocess.run(['grep','-rhoE',r'^\s*(pub(\([a-z]+\))? )?(const |async |unsafe )*(fn|struct|enum|trait|type|const|static|mod) '+i+r'\b','/home/user/tcl-lsp/rust/tcl-compiler/src'],capture_output=True,text=True).stdout.strip().split('\n')
    vis=sorted(set(x.strip().split(' ')[0] if x.strip().startswith('pub') else 'priv' for x in g if x.strip()))
    print(n,i,vis,sorted(files[i])[:3])
