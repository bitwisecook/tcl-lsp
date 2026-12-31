import re,subprocess,sys,collections
R='/tmp/steward/tcllib-';L=[]
for k in('src','wide'):
    for l in open(f'/home/user/out/check-31c5fbb9/raw-{k}.txt'):
        m=re.match(r"p10m vs p9ek ADDED (\S+?):(\d+):(\d+): warning (W21[03]) +Variable '([^']*)'",l)
        if m:L.append((f'{R}{k}/{m[1]}',)+m.groups()[1:])
for f in dict.fromkeys(x[0] for x in L):
    t=open(f,errors='replace').read();u=re.sub(r'(?<![\w$:-])(eval|uplevel)\b',lambda m:m[1].replace('eval','puts').replace('uplevel','putsxxx'),t);u=re.sub(r'(?<![\w$:-])source\b','xource',u);open('/tmp/r/m10/n.tcl','w').write(u)
    o={b:subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl8.6','/tmp/r/m10/n.tcl'],capture_output=True,text=True).stdout for b in('v227','p9ek')}
    for x in L:
        if x[0]==f:print(*['yes' if re.search(rf":{x[1]}:\d+: warning {x[3]} +Variable '{re.escape(x[4])}'",o[b]) else 'NO' for b in o],f[21:],*x[1:])
