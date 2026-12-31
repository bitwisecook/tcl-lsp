"""own.py SERVER LANG: the issues' own actions on their own examples, with the text after each edit."""
import sys,re,pathlib,tempfile
sys.path.insert(0,'/mnt/project-files/chunk-13/edits')
import qlib,issues,tcl_probe as T
import summary_act as S
srv,lang=sys.argv[1:3]
root=pathlib.Path(tempfile.mkdtemp())
own={'3706':('01',),'3709':('01','02','03','04','05','06','07'),'3735':('01','02','03')}
with T.LspSession(root,pathlib.Path(srv),60) as s:
    for k,t in qlib.P.items():
        i,n=k[1:].split('_')
        if n not in own.get(i,('01',)): continue
        f=root/(k+'.tcl'); f.write_text(t); uri=s.open(f,lang); ds=qlib.diags(s,uri); seen=set()
        ends=[j for j in range(len(t)+1)]
        rs=[d['range'] for d in ds]+[{'start':qlib.pos(t,j),'end':qlib.pos(t,j)} for j in ends]
        lines=t.split('\n')
        rs+=[{'start':{'line':a,'character':len(x)-len(x.lstrip())},'end':{'line':a,'character':len(x)}} for a,x in enumerate(lines) if x.strip()]
        print('##',k,'warnings',sorted({d['code'] for d in ds}))
        for r in rs:
            for a in qlib.actions(s,uri,r,ds):
                if not re.search(S.ACT[int(i)],a['title']): continue
                if a.get('disabled'): key=(a['title'],'refused: '+a['disabled']['reason'])
                elif a.get('edit'): key=(a['title'],T.apply_document_edit(t,uri,s.encoding,a['edit']))
                else: continue
                if key not in seen: seen.add(key); print('--',key[0]); print('   '+key[1].replace('\n','\n   '))
