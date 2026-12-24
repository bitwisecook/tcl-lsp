import sys
from val import go
W=lambda b,a='':'proc p {} {\n%s\n}\nputs [catch {p %s} m]:$m'%(b,a)
P={}
def a(k,b):P[k]=W(b)
a('regsub','set n abc\nregsub b $n X n\nreturn $n'); a('regsuball','set n abcb\nset c [regsub -all b $n X n]\nreturn $n$c'); a('lassign','set n 1\nlassign $n n\nreturn $n'); a('lassign2','set a 1\nset b 2\nlassign [list $b $a] a b\nreturn $a$b')
a('scan','set n 12\nscan $n %d n\nreturn $n');a('scan2','set n "3 4"\nscan $n "%d %d" m n\nreturn $m$n');a('regexp','set n abc\nregexp {b.} $n n\nreturn $n');a('regexp2','set n abc\nif {[regexp {(b)} $n -> n]} {return $n}\nreturn no')
a('foreach','set n {1 2}\nforeach n $n {append r $n}\nreturn $r$n');a('foreach2','set a 1\nset b 2\nforeach {a b} [list $b $a] {}\nreturn $a$b');a('foreach3','set a {1 2}\nset b {3 4}\nforeach a $b b $a {append r $a$b}\nreturn $r');a('foreachbr','set n {1 2}\nforeach n $n {break}\nreturn $n')
a('catch','set n {expr 1+1}\ncatch $n n\nreturn $n');a('catchbr','set n 4\ncatch {expr {$n+1}} n\nreturn $n');a('catch3','set n 4\nset o 5\ncatch {error $n$o} n o\nreturn $n')
a('incr','set n 2\nincr n $n\nreturn $n');a('append','set n ab\nappend n $n\nreturn $n');a('append2','set n ab\nappend n c$n $n\nreturn $n');a('lappend','set n {a b}\nlappend n $n\nreturn $n');a('lset','set n {a b}\nlset n 0 $n\nreturn $n');a('lset2','set i 1\nset n {0 0}\nlset n $i $i\nreturn $n')
a('setself','set n 2\nset n [expr {$n*3}]\nreturn $n');a('setself2','set n a\nset n $n$n\nreturn $n');a('setn','set n a\nset n [string toupper $n]\nreturn $n')
a('gets','set f [open /etc/hostname]\ngets $f f2\nset n $f\ncatch {gets $n n}\nclose $f\nreturn [string length $n]');a('vwait','set n k\nupvar 0 $n z\nset z 4\nreturn $k')
a('dictset','set d {}\nset k a\ndict set d $k $k\nreturn $d');a('dictset2','set d {a 1}\ndict set d b $d\nreturn $d');a('dictupd','set d {a 1}\ndict update d a d2 {set d2 5}\nreturn $d');a('dictwith','set d {n 1}\nset n 7\ndict with d {incr n}\nreturn $d$n');a('dictfor','set k {a 1 b 2}\ndict for {k v} $k {append r $k$v}\nreturn $r')
a('dictget','set v {a 9}\nset v [dict get $v a]\nreturn $v');a('binscan','set n AB\nbinary scan $n a1a1 m n\nreturn $m$n');a('unset','set n 1\nset n [list $n [unset n]]\nreturn $n');a('try','set n 3\ntry {error $n} on error {n} {append n x}\nreturn $n')
a('loop','set n 1\nforeach i {1 2 3} {scan [expr {$n*2}] %d n}\nreturn $n');a('loop2','set n abcb\nwhile {[regsub b $n X n]} {}\nreturn $n');a('for','set s aaa\nfor {set i 0} {[regsub a $s b s]} {incr i} {}\nreturn $i$s');a('branch','set n abc\nif {[clock seconds]>0} {regsub b $n X n}\nreturn $n');a('sw','set n abc\nswitch -- $n abc {regsub b $n X n} default {}\nreturn $n')
a('arr','set a(1) abc\nregsub b $a(1) X a(1)\nreturn $a(1)');a('arridx','set i 1\nset a(1) abc\nregexp {b} $a($i) i\nreturn $i');a('quoted','set n abc\nregsub b "$n-$n" X n\nreturn $n');a('nested','set n abc\nregsub b [string trim $n] X n\nreturn $n');a('nestedcmd','set n abc\nset r [regsub b $n X n]\nreturn $r$n')
a('expand','set n {b abc}\nregsub {*}$n X n\nreturn $n');a('lmap','set n {1 2}\nset r [lmap n $n {expr {$n*2}}]\nreturn $r');a('glob','global n\nset n abc\nregsub b $n X n\nreturn $n');a('swap','set a 1\nset b 2\nforeach {a b} [list $b $a] break\nreturn $a$b')
a('unsetloop','set l {a b}\nforeach l $l {append r $l; unset l}\nreturn $r');a('subst','set n {$x}\nset x 3\nset n [subst $n]\nreturn $n');a('eval','set n {set n 5}\neval $n\nreturn $n');a('upl','set n abc\nuplevel 0 [list regsub b $n X n]\nreturn $n')
P['top']='set n abc\nregsub b $n X n\nputs $n';P['param']='proc p {n} {regsub b $n X n; return $n}\nputs [p abc]';P['byname']='proc h {v nm} {upvar 1 $nm x; set x <$v>}\nproc p {} {set n 1; h $n n; return $n}\nputs [p]'
D={'dead1':'proc p {} {set n dEAd\nset n 2\nreturn $n}\nputs [p]','dead2':'proc p {x} {set n dEAd\nregsub b $x X n\nreturn $n}\nputs [p abc]','dead3':'proc p {x} {set n dEAd\nforeach n $x {append r $n}\nreturn $r}\nputs [p {1 2}]','dead4':'proc p {x} {set n dEAd\nlassign $x n\nreturn $n}\nputs [p {1 2}]'}
if __name__=='__main__':
    import subprocess
    go({**P,**D},sys.argv[1:],tuple(open('V').read().split()))
    for b in sys.argv[1:]:
        o={}
        for k,v in D.items():
            open('d.tcl','w').write(v+'\n');t=subprocess.run([b,'opt','--profile','full','--dialect','tcl8.6','d.tcl'],capture_output=True,text=True).stdout
            o[k]='kept' if any('dEAd' in l for l in t.split('\n') if not l.lstrip().startswith('#')) else 'removed'
        print('dead',b[-9:],o)
