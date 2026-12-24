import subprocess
B='/home/user/w/base/target/ci/tcl'
forms=['puts $a([incr i])','set z $a([incr i])','set z "q$a([incr i])"','foreach e $a([incr i]) {puts $i}','set z [expr {$a([incr i])}]','if {$a([incr i]) eq "x"} {puts yes}','while {$a([incr i]) ne "y"} {}','switch $a([incr i]) {x {puts $i}}','if {"$a([incr i])" eq "x"} {puts $i}']
bad=n=0
for V in ('8.4','8.5','8.6','9.0','9.1'):
  for f in forms+['return $a([incr i])$i']:
    if V=='8.4' and ' eq ' in f and 0: continue
    s='array set a {1 x 2 y}\nproc p {} { global a; set i 0; %s; puts $i }\nputs [p]\n'%f
    run=lambda t:(lambda r:r.stdout+r.stderr)(subprocess.run(['tclsh'+V],input=t,capture_output=True,text=True,timeout=20))
    o=subprocess.run([B,'opt','--profile','full','--dialect','tcl'+V,'--source',s],capture_output=True,text=True).stdout
    n+=1
    if not o.strip() or run(s)!=run(o): bad+=1; print(V,f,'\n',o)
print(n,'cases',bad,'wrong')
