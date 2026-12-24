import subprocess,sys,tempfile,os
S=os.path.dirname(os.path.abspath(__file__)); tcl=sys.argv[1]
def run(t):
    p=S+'/_j.tcl'; open(p,'w').write(t)
    r=subprocess.run([S+'/jimsh',p],capture_output=True,text=True,timeout=10); return r.stdout,r.returncode,r.stderr
n=bad=0
for prog in open(S+'/sugar.txt').read().split('%%\n'):
    want=run(prog)
    if want[1]: print('ORIGINAL FAILS',prog,want)
    for t in ([],['--compact'],['--aggressive'],['--compact','--isolated'],['--aggressive','--isolated'],['opt']):
        p=S+'/_s.tcl'; open(p,'w').write(prog)
        cmd=[tcl,'opt','--profile','full','--dialect','jim',p] if t==['opt'] else [tcl,'minify',*t,'--dialect','jim',p]
        o=subprocess.run(cmd,capture_output=True,text=True)
        if o.returncode: print('TOOL',cmd,o.stderr[:300]); continue
        got=run(o.stdout); n+=1
        if got[:2]!=want[:2]: bad+=1; print('BAD',t,'\n ',o.stdout.strip().replace('\n','\n  '),'\n ',got[2].strip()[-90:] or got[0],'want',want[0])
print(n,'runs',bad,'wrong')
