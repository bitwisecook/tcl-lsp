import json,subprocess,os,sys
NEW,OLD=sys.argv[1:3]
B=os.path.expanduser(os.environ.get('STEWARD','~/src/tcl-lsp-steward')+'/bin/');W='/tmp/steward-b7';os.makedirs(W,exist_ok=True);os.chdir(W)
def r(c):
    try:p=subprocess.run(c,capture_output=True,timeout=15,stdin=subprocess.DEVNULL);return (p.stdout.decode('utf8','replace'),p.returncode!=0,p.stderr.decode('utf8','replace')[:120])
    except subprocess.TimeoutExpired:return ('TIMEOUT',True,'')
n={}
for i,l,t in json.load(open(''+os.path.dirname(os.path.abspath(__file__))+'/b7.json')):
    n[i]=n.get(i,0)+1;k=f'{i}-{n[i]}';f=k+'.tcl';open(f,'w').write(t);o=[]
    for v in ('8.4','8.5','8.6','9.0','9.1'):
        c=r([B+'tclsh'+v,f])
        for b in (OLD,NEW):
            for e,x in (('vm',[B+'tclvm-'+b,'--tcl-version',v,f]),('rs',[B+'run_script-'+b,'--quiet','--tcl-version',v,f])):
                g=r(x);o.append((v,b,e,g[:2]==c[:2],c,g))
    s=lambda b:' '.join(f'{v}{e}' for v,q,e,ok,_,_ in o if q==b and not ok) or 'ok'
    print('@@',k,l,'| old:',s(OLD),'| new:',s(NEW),'| C 8.6:',repr(o[8][4][0][:70]),'err' if o[8][4][1] else '')
    if '-v' in sys.argv:
        for v,q,e,ok,c,g in o:
            if q==NEW and not ok and v in('8.6','9.0'):print('    ',v,e,'C',repr(c)[:200],'\n         G',repr(g)[:200])
