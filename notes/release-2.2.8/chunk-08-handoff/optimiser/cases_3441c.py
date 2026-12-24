C={}
W={'l':'eval [list set ::$nm 7]','q':'eval "set ::$nm 7"','w':'eval set ::$nm 7','gl':'eval [list global $nm]; set $nm 7','gq':'eval "global $nm"; set $nm 7','lit':'eval [list set ::g $nm]','c':'catch "set ::g $nm"','up':'uplevel 0 [list set ::g $nm]','vr':'eval [list variable $nm 7]','ns':'eval [list namespace eval :: "set g 7"]','up0':'eval [list upvar #0 $nm v]; set v 7','app':'eval lappend ::g $nm','ap2':'eval [list apply {{n} {set ::g $n}} $nm]','un':'eval [list unset ::$nm]; eval [list set ::$nm 4]','two':'eval "set a 1; set ::g $nm"','cmd':'eval [list set ::g [string length $nm]]'}
for k,w in W.items():
    C[f'g-{k}-fwd']=f'proc w {{nm}} {{{w}}}\nset g 1\nw g\nputs $g\n'
    C[f'g-{k}-emb']=f'proc w {{nm}} {{{w}; return ok}}\nset g 1\nputs [w g]\nputs $g\n'
    C[f'g-{k}-proc']=f'proc w {{nm}} {{{w}}}\nproc p {{}} {{global g; set g 1; w g; return $g}}\nputs [p]\n'
    C[f'g-{k}-cond']=f'proc w {{nm}} {{{w}; return 1}}\nset g 1\nif {{[w g]}} {{puts $g}}\n'
O={'g':'proc get {v} {upvar 1 $v a; return $a}\n'}
S={'el':'set r [eval [list get $n]]','eq':'set r [eval "get $n"]','ew':'set r [eval get $n]','es':'set r [eval [list set $n]]','ei':'eval [list incr $n]; set r $x','eq2':'eval "set r \\$$n"','up':'set r [uplevel 0 [list get $n]]','ca':'catch "get $n" r','if':'set r [if 1 "get $n"]','lx':'set r [eval [list get x]]','nest':'set r [eval [list eval [list get $n]]]','nestq':'set r [eval "eval \\[list get $n\\]"]','ls':'set r [eval [list lindex [get $n] 0]]'}
for k,s in S.items():
    C['o-'+k]=O['g']+f'proc p {{n}} {{set x 9; {s}; return $r}}\nputs [p x]\n'
    C['oc-'+k]=O['g']+f'proc p {{}} {{set x 9; set n x; {s}; return $r}}\nputs [p]\n'
    C['ot-'+k]=O['g']+f'set x 9; set n x; {s}; puts $r\n'

W['ds']='set ::$nm 7';W['dg']='global $nm; set $nm 7';W['dv']='variable $nm 7';W['u0']='uplevel #0 [list set $nm 7]';W['u1']='uplevel #0 "set $nm 7"'
for k,w in W.items():
    C[f'g-{k}-cond']=f'proc w {{nm}} {{{w}; return 1}}\nset g 1\nif {{[w g]}} {{puts $g}}\n'
    C[f'g-{k}-sw']=f'proc w {{nm}} {{{w}; return 1}}\nset g 1\nswitch [w g] {{1 {{puts $g}} default {{puts z}}}}\n'
    C[f'g-{k}-else']=f'proc w {{nm}} {{{w}; return 0}}\nset g 1\nif {{[w g]}} {{puts a}} else {{puts $g}}\n'
    C[f'g-{k}-elif']=f'proc w {{nm}} {{{w}; return 1}}\nset k 0\nset g 1\nif {{$argc > 5}} {{puts a}} elseif {{[w g]}} {{puts $g}}\n'
    C[f'g-{k}-inner']=f'proc w {{nm}} {{{w}; return 1}}\nset g 1\nif {{$argc == 0}} {{w g; puts $g}}\n'
