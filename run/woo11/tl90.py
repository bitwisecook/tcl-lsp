import subprocess,json,collections,sys
F=[f for n in('files-src','files-wide') for f in open('/tmp/steward/run/'+n).read().split('\n') if f]
G=[f for f in F if any(w in open(f,errors='replace').read() for w in('oo::','TclOO'))]
def run(b,V):
    o=[]
    P=[subprocess.Popen(['/home/user/bin/tcl-'+b,'diag','--json','--dialect','tcl'+V]+G[i::2],stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True) for i in range(2)]
    for p in P:o+=json.loads(p.communicate()[0])
    return {(f['file'].split('/',4)[-1],x['line'],x['code'],x['message'][:150]) for f in o for x in f['diagnostics']}
for V in('9.0','9.1'):
    a,b=run('p11w',V),run('p10z',V);print(V,len(G),'files',len(a),len(b));[print('ADDED',*x) for x in sorted(a-b)];[print('GONE',*x) for x in sorted(b-a)]
