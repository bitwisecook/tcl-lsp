"""`upvar 0 v w` and its relatives: a second name for a variable of the same frame. usage as procgen.py"""
from renlib import add,main
import procgen
from renlib import P
P.clear()
FORM={'0':'upvar 0 v w','0b':'upvar 0 {v} w','0q':'upvar 0 "v" w','two':'set x 5\nupvar 0 v w x y','arr':'upvar 0 a(v) w','h0':'upvar #0 v w','lev':'set l 0\nupvar $l v w','sub':'upvar 0 [list v] w','dyn':'set n v\nupvar 0 $n w','q':'upvar 0 ::v w','self':'upvar 0 v ::n::w'}
USE={'read':'puts $w','write':'set w 7\nputs $v','incr':'incr w\nputs $v,$w','unset':'unset w\nputs [info exists v]','both':'set v 8\nputs $w','app':'append w z\nputs $v','braced':'puts ${w}${v}'}
for f,ft in FORM.items():
    for u,ut in USE.items():
        if f=='arr': pre='set a(v) 1\nset v 1\n'
        elif f in('h0','q'): pre='global v\nset v 1\n'
        else: pre='set v 1\n'
        if f=='self': ut=ut.replace('$w','$::n::w').replace(' w',' ::n::w').replace('${w}','${::n::w}')
        ns='namespace eval n {}\n'
        body=pre+ft+'\n'+ut
        top=body.replace('global v\n','').replace('upvar 0 v w\nunset','upvar 0 v w\nunset')
        add(f'up.top.{f}.{u}',ns+top+'\n','v w')
        add(f'up.proc.{f}.{u}',ns+'proc p {} {\n'+body+'\n}\np\n','v w')
        add(f'up.param.{f}.{u}',ns+'proc p {v} {\n'+body+'\n}\np 3\n','v w') if f not in('h0','q') else None
        add(f'up.meth.{f}.{u}',ns+'oo::class create C {\nmethod p {} {\n'+body+'\n}\n}\n[C new] p\n','v w')
        if f not in('h0','q'):
            add(f'up.ivar.{f}.{u}',ns+'oo::class create C {\nvariable v\nmethod p {} {\n'+body+'\n}\nmethod q {} {puts $v}\n}\nset o [C new]\n$o p\ncatch {$o q}\n','v w')
        add(f'up.eval.{f}.{u}',ns+'namespace eval n {\nvariable v 1\n'+body.replace('global v\n','')+'\n}\n','v w')
        add(f'up.lam.{f}.{u}',ns+'apply {{} {\n'+body+'\n}}\n','v w')
if __name__=='__main__': main()
