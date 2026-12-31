"""Does a rename whose answer varies break the program when it is accepted? python3 broken.py BUILD...  TIMES servers per program (arg-inherit-0-two, copy-forward-0-two of wways/small/r3.py)."""
import sys,os,re,subprocess,tempfile,pathlib,collections,runpy
W='/mnt/project-files/release-2.2.8';B=sys.argv[1:];sys.argv=['x','x','8.6'];sys.path[:0]=[W+'/woren',W+'/wways/small'];import renlib as L
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
L.main=lambda:None;runpy.run_path(W+'/wways/small/r3.py',run_name='__main__')
def run(fs):
    d=tempfile.mkdtemp()
    for f,t in fs.items():pathlib.Path(d,f).write_text(t)
    r=subprocess.run(['tclsh8.6','main.tcl'],cwd=d,capture_output=True,text=True,timeout=20);return r.returncode,r.stdout,r.stderr.split('\n')[0]
for n,(f,l,c) in {'arg-inherit-0-two':('a.tcl',1,8),'copy-forward-0-two':('main.tcl',3,3)}.items():
    fs=L.P[n][0];print('=====',n);[print(f'--- {a}\n{t}') for a,t in fs.items()] if os.environ.get('SHOW') else 0;base=run(fs);print('base',base)
    for b in B:
        k=collections.Counter()
        for _ in range(int(os.environ.get('TIMES','16'))):
            d=pathlib.Path(tempfile.mkdtemp());[(d/a).write_text(t) for a,t in fs.items()]
            with T.LspSession(d,pathlib.Path('/home/user/bin/tcl-lsp-server-'+b),60) as s:u={a:s.open(d/a,'tcl8.6') for a in fs};r=T.op_rename(s,u[f],{'line0':l,'col0':c},'zfresh')
            if r.get('error'):k['refused']+=1;continue
            if not r['locations']:k['none']+=1;continue
            o={a:t.split('\n') for a,t in fs.items()}
            for e in sorted(r['locations'],key=lambda e:-e['col0']):a=e['file'].split('/')[-1];x=o[a][e['line0']];o[a][e['line0']]=x[:e['col0']]+e['new_text']+x[e['end_col0']:]
            g=run({a:'\n'.join(t) for a,t in o.items()});k[('ok' if (g[0],g[1].replace('zfresh','sum'))==base[:2] else 'BREAK '+str(g[2])[:90])+f" {len(r['locations'])} edits "+' '.join(sorted(e['file'].split('/')[-1]+':'+str(e['line0']+1) for e in r['locations']))]+=1
        print(' ',b,dict(k),flush=True)
