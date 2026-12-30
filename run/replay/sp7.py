import subprocess,os,sys,time
H=os.path.expanduser(os.environ.get('STEWARD','~/src/tcl-lsp-steward')+'/');B=H+'bin/';W='/tmp/steward-sp7';os.makedirs(W,exist_ok=True);os.chdir(W)
L=H+'tcl/src-9-0-5/library'
P={3640:'proc p {n} {for {set i 0} {$i<$n} {incr i} {lappend l $i}; llength $l}\nforeach n {5000 20000 80000} {puts "$n [lindex [time {p $n}] 0]"}\n',
'3640arr':'proc p {n} {for {set i 0} {$i<$n} {incr i} {lappend l(a) $i}; llength $l(a)}\nforeach n {5000 20000 80000} {puts "$n [lindex [time {p $n}] 0]"}\n',
'3640shared':'proc p {} {set l {a b}; set m $l; lappend l c; return "$l|$m"}\nputs [p]\n',
3641:'proc mk n {for {set i 0} {$i<$n} {incr i} {lappend l k$i $i}; return $l}\nproc g {d n} {for {set i 0} {$i<2000} {incr i} {dict get $d k[expr {$i*7%$n}]}}\nforeach n {200 2000 20000} {set d [dict merge [mk $n]]; puts "$n [expr {[lindex [time {g $d $n}] 0]/2000.0}]"}\n',
'3641set':'proc b n {set d {}; for {set i 0} {$i<$n} {incr i} {dict set d k$i $i}; dict size $d}\nputs [lindex [time {b 20000}] 0]\n',
3645:'puts [lindex [time {catch {string length}}] 0]\nputs [lindex [time {catch {dict get}}] 0]\nputs [lindex [time {catch {array get}}] 0]\n',
'3645ev':'after 0 {string length}; after 5 {set d 1}; vwait d; puts $errorInfo\n',
3647:'puts [lindex [timerate {set x 1} 1 1] 2]\n',
3625:'puts [time {source $::env(TCL_LIBRARY)/init.tcl}]\nputs [time {source $::env(TCL_LIBRARY)/tcltest/tcltest.tcl}]\n',
3621:'puts [package require tcltest]\n',
2978:'source '+W+'/big.tcl\nputs [p19999 1 2]\n'}
open('big.tcl','w').write(''.join('proc p%d {a b} {return [list $a $b %d]}\n'%(i,i) for i in range(20000)))
for k,t in P.items():
    f=f'{k}.tcl';open(f,'w').write(t);v='8.6' if k==3647 else '9.0'
    env=dict(os.environ)
    if k in(3625,3621):env['TCL_LIBRARY']=L
    C=[('C',[B+'tclsh'+v,f])]
    for b in sys.argv[1:]:C+=[(b+' vm',[B+'tclvm-'+b,'--tcl-version',v,f]),(b+' rs',[B+'run_script-'+b,'--quiet','--tcl-version',v,f])]
    print('##',k)
    for n,c in C:
        s=time.time()
        try:r=subprocess.run(c,capture_output=True,text=True,timeout=90,env=env);o=(r.stdout.strip().replace('\n',' | ')+' '+r.stderr.strip().replace('\n',' ; ')[:90])[:170]
        except subprocess.TimeoutExpired:o='TIMEOUT'
        print('  %-6s %6.2fs %s'%(n,time.time()-s,o),flush=True)
