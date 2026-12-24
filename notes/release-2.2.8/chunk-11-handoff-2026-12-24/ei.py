import subprocess,sys
S='/tmp/claude-0/s/431848719114/scratchpad/'
P={
'code':'set errorCode none\ncatch {error boo {} {A B}}\nputs $errorCode\n','info':'set errorInfo zz\ncatch {error boo}\nputs [string range $errorInfo 0 2]\n',
'q':'set ::errorCode none\ncatch {error boo {} {A B}}\nputs $::errorCode\n','q2':'set ::errorCode none\ncatch {error boo {} {A B}}\nputs $errorCode\n','q3':'set errorCode none\ncatch {error boo {} {A B}}\nputs $::errorCode\n',
'proc':'proc f {} {error boo {} {A B}}\nset errorCode none\ncatch f\nputs $errorCode\n','cmd':'set errorCode none\ncatch {expr {1/0}}\nputs $errorCode\n','unk':'set errorCode none\ncatch {nosuch}\nputs $errorCode\n',
'qproc':'proc p {} {set ::errorCode none; catch {error boo {} {A B}}; puts $::errorCode}\np\n','gproc':'proc p {} {global errorCode; set errorCode none; catch {error boo {} {A B}}; puts $errorCode}\np\n',
'local':'proc p {} {set errorCode none; catch {error boo {} {A B}}; puts $errorCode}\np\n','if':'set errorCode none\nif {[catch {error boo {} {A B}}]} {puts $errorCode}\n',
'loop':'set errorCode none\nforeach i {1 2} {if {$errorCode eq "none"} {puts first} else {puts later}\ncatch {error boo {} {A B}}}\n',
'cond':'set errorCode none\ncatch {error boo {} {A B}}\nif {$errorCode eq "none"} {puts ok} else {puts bad}\n','try':'set errorCode none\ncatch {error x} m\nset errorCode $m\nputs $errorCode\n',
'ret':'set errorCode none\ncatch {return -code error -errorcode {Q R} x}\nputs $errorCode\n','ns':'namespace eval n {set ::errorCode none; catch {error boo {} {A B}}; puts $::errorCode}\n',
'eval':'set errorCode none\ncatch {eval {error boo {} {A B}}}\nputs $errorCode\n','sum':'set errorCode 1\ncatch {error boo {} 5}\nputs [expr {$errorCode+1}]\n','keep':'set errorCode a\nputs $errorCode\nset errorCode b\nputs $errorCode\n'}
for v in sys.argv[2].split(','):
  bad=[]
  for k,p in P.items():
    open('/dev/shm/x.tcl','w').write(p);o=subprocess.run([S+'bin/'+sys.argv[1],'opt','--profile','full','--dialect','tcl'+v,'/dev/shm/x.tcl'],capture_output=True,text=True).stdout;open('/dev/shm/y.tcl','w').write(o)
    a,c=[subprocess.run([S+'pin/tclsh'+v,f],capture_output=True,text=True) for f in('/dev/shm/x.tcl','/dev/shm/y.tcl')]
    if (a.stdout,a.stderr)!=(c.stdout,c.stderr): bad.append(k); print(v,k,repr(o.split('# ---')[0]) if v=='8.6' else '')
  print(v,len(P),'programs',len(bad),'wrong')
