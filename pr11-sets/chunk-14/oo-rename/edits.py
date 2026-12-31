import sys,pathlib,tempfile,importlib
sys.path[:0]=['/tmp/oo','/home/user/tcl-lsp/.claude/skills/tcl-probe']
import renlib,tcl_probe as T; importlib.import_module(sys.argv[2])
for a in sys.argv[3:]:
    n,at,new=a.split(','); fn,l,c=at.split(':'); files=renlib.P[n][0]
    r=pathlib.Path(tempfile.mkdtemp())
    for f,t in files.items(): (r/f).write_text(t)
    with T.LspSession(r,pathlib.Path(sys.argv[1]),60) as s:
        for f in files: u=s.open(r/f,'tcl8.6'); uris=(f==fn and u) or locals().get('uris')
        x=T.op_rename(s,uris,{'line0':int(l)-1,'col0':int(c)-1},new)
        print(n,x.get('error') or [(e['file'].split('/')[-1],e['line0']+1,e['col0']+1,e['new_text']) for e in x['locations']])
