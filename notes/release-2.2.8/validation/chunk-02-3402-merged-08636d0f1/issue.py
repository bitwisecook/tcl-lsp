import subprocess,sys,re
T=sys.argv[1]
C=lambda r:f'when CLIENT_ACCEPTED {{\n    set mode "a1"\n}}\nwhen HTTP_REQUEST {{\n    {r}\n}}\n'
live=[C(r) for r in ['if {[catch {pool $mode}]} { reject }','if {[catch {HTTP::header insert X $mode} err]} { log local0. $err }','if {[catch {string length $mode} n]} { log local0. $n }','after 100 { log local0. $mode }','set r [eval {set mode}]; log local0. $r','catch {log local0. $mode}','set r [catch {log local0. $mode}]; log local0. $r','eval {log local0. $mode}','log local0. [subst {$mode}]']]
A='set authed 1';R='if {[info exists authed]} { pool a }'
live+=[f'when HTTP_REQUEST {{\n    {R}\n    {A}\n}}\n']+[f'when {e} {{\n    {A}\n}}\nwhen HTTP_REQUEST {{\n    {R}\n}}\n' for e in('HTTP_RESPONSE','LB_SELECTED')]
dead=['when CLIENT_ACCEPTED {\n    set mode a1\n}\n','when HTTP_REQUEST {\n    set authed 1\n    set authed 2\n    log local0. $authed\n}\n','when HTTP_REQUEST {\n    set mode a1\n}\nwhen CLIENT_ACCEPTED {\n    log local0. $mode\n}\n']
bad=0
for k,L in(('live',live),('dead',dead)):
  for t in L:
    f='/tmp/r3402/x.irul';open(f,'w').write(t)
    o=subprocess.run([T,'opt','--dialect','f5-irules',f],capture_output=True,text=True).stdout.split('# ----')[0]
    d=subprocess.run([T,'diag','--dialect','f5-irules',f],capture_output=True,text=True).stdout
    w='set mode' if 'mode' in t else 'set authed 1'; kept=w in o; hint=bool(re.search('W211|W220',d))
    ok=(kept and not hint) if k=='live' else not kept; bad+=not ok
    print('ok ' if ok else 'BAD',k,'kept' if kept else 'removed','hint' if hint else '-',t.replace('\n',' ')[:110])
print('bad',bad)
