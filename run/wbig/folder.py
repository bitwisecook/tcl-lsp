"""One rename with only a small folder open: python3 folder.py FOLDER FILE PATTERN BUILD...   Prints time and every edit; the last line says whether the builds agree."""
import sys,re,time,pathlib
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
R=pathlib.Path(sys.argv[1]).resolve();f=R/sys.argv[2];t=f.read_text(errors='replace');i=re.search(sys.argv[3],t).start(1);l=t.count('\n',0,i);c=i-(t.rfind('\n',0,i)+1);o={}
for b in sys.argv[4:]:
    with T.LspSession(R,pathlib.Path('/home/user/bin/tcl-lsp-server-'+b),300) as s:
        C=s.client
        while not C.send_request('workspace/executeCommand',{'command':'tcl-lsp.workspaceDiagnosticsIdle'},timeout=120):time.sleep(.2)
        u=s.open(f,'tcl8.6');a=time.time()
        try:r=C.send_request('textDocument/rename',{'textDocument':{'uri':u},'position':{'line':l,'character':c},'newName':'zfresh'},timeout=300) or {}
        except RuntimeError as e:o[b]=[re.sub(r'\s+',' ',str(e))]
        else:o[b]=sorted(f'{v.split(R.name+"/",1)[-1]}:{d["range"]["start"]["line"]+1}:{d["range"]["start"]["character"]+1}' for v,z in [(v,z) for v,z in (r.get('changes') or {}).items()]+[(q['textDocument']['uri'],q['edits']) for q in r.get('documentChanges') or [] if 'edits' in q] for d in z)
        print(b,f'{time.time()-a:.2f} s',len(o[b]),*o[b],flush=True)
x=[*o.values()];print('SAME' if all(q==x[0] for q in x) else 'DIFFERENT')
