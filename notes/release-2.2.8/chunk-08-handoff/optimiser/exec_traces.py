import subprocess,pathlib,concurrent.futures as cf
S='/tmp/claude-0/s/409314351984/scratchpad/'
C={
'exec-set':'proc cb args {puts [lindex $args 0]}\nproc p {} {set a 1; return 2}\ntrace add execution set enter cb\np\n',
'exec-leave':'proc cb args {incr ::k}\nproc p {} {set a 1; return 2}\ntrace add execution set leave cb\nset k 0\np\nputs $k\n',
'exec-expr':'proc cb args {incr ::k}\nset k 0\ntrace add execution expr enter cb\nputs [expr {1+2}]\nputs $k\n',
'exec-llength':'proc cb args {incr ::k}\nset k 0\ntrace add execution llength enter cb\nputs [llength {a b}]\nputs $k\n',
'exec-top':'proc cb args {puts hit}\ntrace add execution set enter cb\nset a 1\nset a 2\nputs $a\n',
'exec-proc':'proc cb args {incr ::k}\nset k 0\nproc sq x {return [expr {$x*$x}]}\ntrace add execution sq enter cb\nputs [sq 3]\nputs $k\n',
'enterstep':'proc cb args {incr ::k}\nproc p {} {set a 1; set b 2; return $b}\ntrace add execution p enterstep cb\nset k 0\np\nputs $k\n',
'leavestep':'proc cb args {incr ::k}\nproc p {} {set a 1; set b 2; return $b}\ntrace add execution p leavestep cb\nset k 0\np\nputs $k\n',
}
def one(a):
    n,v,p=a; f=pathlib.Path(f'{n}-{v}-{p}.tcl'); f.write_text(C[n])
    o=subprocess.run([S+'m/tcl-top1','opt','--profile',p,'--dialect','tcl'+v,str(f)],capture_output=True,text=True).stdout
    g=pathlib.Path(f'{n}-{v}-{p}.o'); g.write_text(o)
    r=lambda x:subprocess.run(['tclsh'+v,str(x)],capture_output=True,text=True,timeout=10)
    w,q=r(f),r(g); return n,v,p,w.stdout+w.stderr[:60],q.stdout+q.stderr[:60],[l[2:6] for l in o.splitlines() if l.startswith('# O')]
with cf.ThreadPoolExecutor(4) as ex:
    for r in ex.map(one,[(n,v,p) for n in C for v in('8.4','8.6','9.1') for p in('standard','full')]): print('OK ' if r[3]==r[4] else 'BAD',*[repr(x) for x in r])
