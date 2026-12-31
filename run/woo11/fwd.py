"""Argument counts of `forward m COMMAND [MEMBER] [prefix]`: python3 fwd.py V NEW OLD. Every built-in command and ensemble member, 0 to 6 arguments, truth: tclsh says `wrong # args`."""
import sys,os,re,subprocess,json,shutil,collections
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:];T=f'/tmp/steward/bin/tclsh{V}';D=f'/tmp/r/woofwd/{V}'
L=subprocess.run([T],input='''foreach c [lsort [info commands]] {if {[catch {namespace ensemble configure $c -map} m]} {puts $c} else {foreach s [lsort [dict keys $m]] {puts "$c $s"}; if {[dict size $m]==0} {puts $c}}}
foreach s {class object} {foreach x [lsort [dict keys [namespace ensemble configure [dict get [namespace ensemble configure info -map] $s] -map]]] {puts "info $s $x"}}
foreach c {string dict array file namespace info chan clock binary encoding interp trace package after} {foreach s {{} } {}}
foreach s {alias aliases bgerror cancel create debug delete eval exists expose hide hidden invokehidden issafe limit marktrusted recursionlimit slaves children share target transfer} {puts "interp $s"}
foreach s {add remove info variable vdelete vinfo} {puts "trace $s"}
foreach s {forget ifneeded names present provide require unknown vcompare versions vsatisfies prefer files} {puts "package $s"}
foreach s {cancel idle info} {puts "after $s"}
''',capture_output=True,text=True).stdout.split('\n')
SKIP=re.compile(r'^(exit|vwait|gets|read|puts|exec|open|socket|cd|load|unload|source|update.*|yield.*|coroutine|tailcall|file (delete|mkdir|rename|copy|tempfile|link|attributes|mtime|atime|tempdir|home)|interp (delete|bgerror|limit|cancel|hide|debug)|chan (gets|read|puts|copy|close|pipe|event|create|push|pop|postevent)|close|fcopy|fileevent|rename|auto_.*|tcl.*|unknown|history.*|pid|after.*|zlib.*|thread.*|cookiejar|timerate|time|foreach|while|for)$')
L=sorted({c for c in L if c and not SKIP.match(c)});P={}
for c in L:
    for pre in('',' a',' -x'):
        for n in range(7):P[f'{re.sub(r"[^a-zA-Z0-9]+","_",c)}{ {"":"",' a':"+a",' -x':"+x"}[pre]}@{n}']=f'oo::class create C {{forward m {c}{pre}}}\nset o [C new]\nset r [$o m{" a"*n}]\n'
K=list(P);shutil.rmtree(D,ignore_errors=True)
for k in K:os.makedirs(f'{D}/{k}');open(f'{D}/{k}/main.tcl','w').write(P[k])
open(D+'/drv.tcl','w').write('foreach d [split [read stdin] \\n] {if {$d eq {}} continue\ninterp create i\nset r [catch {i eval [list source $d/main.tcl]} m]\nputs "@@$r [string map [list \\n \\\\n] $m]"\ncatch {interp delete i}}\n')
def truth(ks):
    r=subprocess.run([T,D+'/drv.tcl'],input='\n'.join(f'{D}/{k}' for k in ks),capture_output=True,text=True,timeout=100);o=re.findall(r'^@@(.*)$',r.stdout,re.M);assert len(o)==len(ks),(ks[len(o)],r.stderr[:200]);return o
def diag(a):
    r=subprocess.run(['/home/user/bin/tcl-'+a[0],'diag','--json','--dialect','tcl'+V]+[f'{D}/{k}/main.tcl' for k in a[1]],capture_output=True,text=True);return json.loads(r.stdout)
Q=[K[i:i+150] for i in range(0,len(K),150)]
with ThreadPoolExecutor(4) as e:
    W=dict(zip(K,[x for l in e.map(truth,Q) for x in l]));R={b:{} for b in B}
    for b in B:
        for l in e.map(diag,[(b,q) for q in Q]):
            for f in l:R[b][f['file'].split('/')[-2]]={(x['code'],x['line'],x['message']) for x in f['diagnostics'] if x['code'] in('E002','E003')}
print(V,len(L),'commands',len(K),'programs, wrong # args in',sum('wrong # args' in w for w in W.values()))
new={k:R[B[0]].get(k,set())-(R[B[1]].get(k,set()) if len(B)>1 else set()) for k in K}
print('new reports',sum(map(bool,new.values())),'right',sum(bool(new[k]) and 'wrong # args' in W[k] for k in K))
runs=[k for k in K if new[k] and W[k][0]=='0'];oth=[k for k in K if new[k] and W[k][0]!='0' and 'wrong # args' not in W[k]]
print('FALSE',len(runs),'other error',len(oth))
for n,l in(('FALSE',runs),('OTHER',oth)):
    for k in l[:int(os.environ.get('SHOW','25'))]:print(n,k,[x[2] for x in new[k]],'|',W[k][:100])
print('OTHER by command',dict(collections.Counter(k.split('@')[0] for k in oth)))
