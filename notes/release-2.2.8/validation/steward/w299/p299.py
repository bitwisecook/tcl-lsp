import sys;from val import go
S='/tmp/claude-0/s/297483460055/scratchpad'
P={
'3162':'proc p {} {set vvv 3; return [eval {set vvv}]}\nputs [p]','3162q':'proc p {} {set live 3; return [eval "set live"]}\nputs [p]',
'3162u':'proc p {} {set v 3; return [uplevel 0 {set v}]}\nputs [p]','3162l':'proc p {} {set v 3; return [eval [list set v]]}\nputs [p]',
'3162c':'proc p {} {set v 3; catch {set v} r; return $r}\nputs [p]','3162i':'proc p {} {set v 3; eval {incr v}; return [eval {set v}]}\nputs [p]',
'3162n':'proc p {} {set v 3; return [eval {eval {set v}}]}\nputs [p]','3162e':'proc p {} {set v 3; return [eval {info exists v}]}\nputs [p]',
'3162r':'set x 3; set r [eval {puts $x}]; set x 5; puts $x','3162v':'proc p {} {set c {set v}; set v 3; return [eval $c]}\nputs [p]',
'3162w':'proc p {} {set v 3; while 1 {return [eval {set v}]}}\nputs [p]',
'3132':'proc p {} {set x 3; if 1 "puts \\[set x\\]"}\np','3132b':'proc p {} {set x 3; foreach i {1 2} "puts \\[set x\\]"}\np',
'3132c':'proc p {} {set x 3; eval "puts \\[set x\\]"}\np','3132d':'proc p {} {set x 3; set x2 4; if 1 "puts \\[expr {\\$x + \\[set x2\\]}\\]"}\np',
'3132e':'proc p {} {set x 3; catch "puts \\[set x\\]"; return}\np',
'3159':'proc p {} {set a(x) 1; if 1 "puts \\$a(x)"}\np','3159b':'proc p {} {set x 3; if 1 "puts \\u0024x"}\np','3159c':'proc p {} {set x 3; if 1 "puts \\x24x"}\np','3159d':'proc p {} {set x 3; if 1 "puts \\044x"}\np',
'3159e':'proc p {} {set k x; set a(x) 1; if 1 "puts \\$a(\\$k)"}\np','3159f':'proc p {} {set x 3; if 1 "puts \\${x}"}\np','3159g':'proc p {} {set a(b) 1; if 1 "puts \\[array size a\\]"}\np',
'3131':'proc p {} {set x 3; apply {{} {upvar 1 x v; puts $v}}}\np','3131u':'proc p {} {set x 3; apply {{} {uplevel 1 {puts $x}}}}\np','3131n':'proc p {} {set x 3; set n x; apply {{n} {upvar 1 $n v; puts $v}} $n}\np',
'3131w':'proc p {} {set x 3; apply {{} {upvar 1 x v; set v 9}}; return $x}\nputs [p]','3131s':'proc p {} {set x 3; set r [apply {{} {upvar 1 x v; return $v}}]; set x 4; return $r$x}\nputs [p]','3131l':'proc p {} {set f {{} {upvar 1 x v; puts $v}}; set x 3; apply $f}\np',
'3161':'proc p {} {set x 3; switch 1 1 "puts \\$x"}\np','3161b':'proc p {} {set x 3; switch a a "puts $x"}\np','3161c':'proc p {} {set x 3; switch b a "puts no" default "puts \\$x"}\np','3161d':'proc p {} {set x 3; switch 1 {1 "puts \\$x"}}\np','3161e':'proc p {} {set x 3; switch 1 1 {puts $x}}\np','3161f':'proc p {} {switch 1 1 "puts a\\tb"}\np',
'3163':'proc p {} {set {a b}(c) 1; puts hi}\ncatch p m; puts $m','3163b':'proc p {} {set a 1; set a(b) 2; puts hi}\ncatch p m; puts $m','3163c':'proc p {} {set a(b) 1; set a 2; puts hi}\ncatch p m; puts $m','3163d':'proc p {} {set x [expr {1/0}]; puts hi}\ncatch p m; puts $m','3163e':'proc p {} {set x $nosuch; puts hi}\ncatch p m; puts $m','3163f':'proc p {} {set x [incr y z]; puts hi}\ncatch p m; puts $m',
'sub':'proc p {} {set x 5; puts $x; set x 6; puts [subst {$x}]}\np','sub2':'proc p {} {set x 5; set t {<$x>}; set r [subst $t]; set x 6; return $r$x}\nputs [p]','sub3':'proc p {} {set x 5; return [subst -nocommands {$x [a]}]}\nputs [p]',
'expr':'proc p {} {set x 5; set r [if 1 {expr {$x+1}}]; set x 7; return $r$x}\nputs [p]','swv':'proc p {} {set x 5; set r [switch a {a {set x}}]; set x 7; return $r$x}\nputs [p]','try':'proc p {} {set x 5; set r [catch {error $x} m]; set x 7; return $m$x}\nputs [p]',
'time':'proc p {} {set x 5; time {append y $x} 2; return $y}\nputs [p]','ns':'set g 3; namespace eval n {puts $::g}; set g 4; puts $g','after':'set x 5; after 0 {puts $x; set done 1}; vwait done; set x 6; puts $x',
'c1':'proc p {} {set dead 1; set x 2; return $x}\nputs [p]','c2':'proc p {} {set x 1; set x 2; return $x}\nputs [p]','c3':'proc p {} {set dead 1; return [eval {set live 2}]}\nputs [p]'}
if __name__=='__main__':
    go(P,sys.argv[1:])
