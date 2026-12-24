# iss.py bin N...: run each ```tcl block of an issue under tclsh, and after opt; also print the W codes
import sys,re,subprocess
b=sys.argv[1]
for n in sys.argv[2:]:
    B=subprocess.run(['gh','api','repos/bitwisecook/tcl-lsp/issues/'+n,'--jq','.body'],capture_output=True,text=True).stdout
    for i,c in enumerate(re.findall(r'```tcl\n(.*?)```',B,re.S)):
        p=f'i{n}-{i}.tcl';open(p,'w').write(c);R=lambda q:subprocess.run(['/usr/local/bin/tclsh8.6',q],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL)
        a=R(p);o=subprocess.run(['../../bin/tcl-'+b,'opt','--profile','full','--dialect','tcl8.6',p],capture_output=True,text=True).stdout;open('o.tcl','w').write(o);g=R('o.tcl')
        d=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl8.6',p],capture_output=True,text=True).stdout
        ok=(a.stdout,a.stderr.split('\n')[0])==(g.stdout,g.stderr.split('\n')[0])
        print(n,i,'same' if ok else 'DIFF',repr(a.stdout[:50]),repr(a.stderr.split('\n')[0][:50]),'' if ok else repr(g.stdout[:60]+g.stderr[:60]),re.findall(r': \w+ +([WTE]\d+) ',d)[:6])
