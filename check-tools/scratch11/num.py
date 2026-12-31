import subprocess,re,os,sys
os.chdir(sys.argv[1])
F={'bI':'binary scan $a I b','bc':'binary scan $a c b','bs':'binary scan $a s b','bw':'binary scan $a w b','bd':'binary scan $a d b','bIu':'binary scan $a Iu b','bH':'binary scan $a H2 b','bB':'binary scan $a B8 b','ba':'binary scan $a a4 b','bIa':'binary scan $a Ia4 b t','sd':'scan $a %d b','sc':'scan $a %c b','sx':'scan $a %x b','ss':'scan $a %s b','sf':'scan $a %f b','sdr':'set b [scan $a %d]','scr':'set b [scan $a %c]','rd':'regexp {^\\d+$} $a b','rds':'regexp {(\\d+)} $a -> b','ra':'regexp {.*} $a b','rn':'set b [regexp x $a]','rsn':'set b [regsub x $a y c]','len':'set b [string length $a]','gc':'set b [gets stdin a]','isint':'if {![string is integer -strict $a]} return; set b $a','incr':'set b $a; incr b','int':'set b [expr {int($a)}]','fmtd':'set b [format %d $a]','ll':'set b [llength $a]','cmp':'set b [string compare $a x]'}
U={'eval':'eval "after $b"','expr':'puts [expr {$b + 1}]','puts':'puts $b','exec':'exec sleep $b'}
K=[(f,u) for f in F for u in U]
for f,u in K:open(f'{f}.{u}.tcl','w').write('proc p {} {\n set b 0\n set a [read stdin]\n %s\n %s\n}\np\n'%(F[f],U[u]))
for b in('v227','p3','p5h','p6'):
    o=subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl8.6']+[f'{f}.{u}.tcl' for f,u in K],capture_output=True,text=True).stdout
    s=set(re.findall(r'/(\w+)\.(\w+)\.tcl:5:\d+: \w+ +T1',o));print(b,{f:' '.join(u for u in U if (f,u) in s) for f in F if any((f,u) in s for u in U)})
