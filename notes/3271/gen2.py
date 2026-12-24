"""Matrix: builtin form x way of reaching it. '@' marks the tested command; 'plain' is the control."""
import pathlib
out=pathlib.Path('/tmp/claude-0/s/686306925273/scratchpad/mx')
# (id, builtin, body, call, params)
F=[]
def f(i,b,body,call='p',params=''): F.append((i,b,body,call,params))
N="\nputs $n"
# direct
f('incr','incr',"set n 41\n@ n"+N); f('incr2','incr',"set n 41\n@ n 2"+N)
f('append','append',"set n 41\n@ n x"+N); f('lappend','lappend',"set n 41\n@ n x"+N)
f('set1','set',"set n 41\nputs [@ n]"); f('set2','set',"set n 41\nputs $n\n@ n 5"+N)
f('unset','unset',"set n 41\n@ n\nputs [info exists n]"); f('regexp','regexp',"set n 41\n@ b abc n"+N)
f('regexpmiss','regexp',"set n 41\n@ q abc n"+N); f('scan','scan',"set n 41\n@ 7 %d n"+N)
f('scanmiss','scan',"set n 41\n@ x %d n"+N); f('regsub','regsub',"set n 41\n@ b abc X n"+N)
f('lset','lset',"set n {a b}\n@ n 1 X"+N); f('lassign','lassign',"set n 41\n@ {7 8} n m\nputs $n$m")
f('gets','gets',"set n 41\nset f [open [info script]]\n@ $f n\nclose $f"+N)
f('binscan','binary',"set n 41\n@ scan ABC a1 n"+N); f('arrset','array',"set n(a) 41\n@ set n {b 5}\nputs $n(a)$n(b)")
f('arrget','array',"set n(a) 41\nputs [@ get n]"); f('arrunset','array',"set n(a) 41\n@ unset n\nputs [info exists n]")
f('dictset','dict',"set n {a 41}\n@ set n b 5"+N); f('dictincr','dict',"set n {a 41}\n@ incr n a"+N)
f('dictwith','dict',"set n {a 41}\nset a 0\n@ with n {incr a}\nputs $n$a"); f('dictupd','dict',"set n {a 41}\n@ update n a v {incr v}"+N)
f('dictfor','dict',"set n 0\n@ for {k v} {a 1 b 2} {incr n $v}"+N)
f('foreach','foreach',"set n 41\n@ x {1 2} {incr n $x}"+N); f('foreachv','foreach',"set n 41\n@ n {1 2} {puts $n}"+N)
f('foreach0','foreach',"set n 41\n@ n {} {puts $n}"+N)
f('if','if',"set n 41\n@ {[clock seconds]>0} {incr n}"+N); f('ifset','if',"set n 41\n@ {[clock seconds]<0} {set n 5}"+N)
f('while','while',"set n 0\n@ {$n<3} {incr n}"+N); f('for','for',"set n 41\n@ {set i 0} {$i<2} {incr i} {incr n}"+N)
f('switch','switch',"set n 41\n@ a {a {incr n}}"+N); f('catch','catch',"set n 41\n@ {incr n}"+N)
f('catcherr','catch',"set n 41\n@ {error x; set n 5}"+N); f('catchvar','catch',"set n 41\n@ {error x} n"+N)
f('eval','eval',"set n 41\n@ {incr n}"+N); f('evals','eval',"set n 41\n@ incr n"+N)
f('uplevel0','uplevel',"set n 41\n@ 0 {incr n}"+N); f('upvar0','upvar',"set n 41\n@ 0 n m\nincr m"+N)
f('upvar0s','upvar',"set n 41\n@ 0 n m\nset m 5"+N); f('time','time',"set n 41\n@ {incr n}"+N)
f('expr','expr',"set n 41\nputs [@ {$n + [incr n]}]"+N); f('exprd','expr',"set n 41\n@ {[incr n]}"+N)
f('exprs','expr',"set n 41\n@ {1 || [set n 5]}"+N); f('subst','subst',"set n 41\nputs [@ {$n[incr n]}]"+N)
f('substd','subst',"set n 41\n@ {[incr n]}"+N); f('global','global',"@ g\nset g 5\npg",'set g 1\nproc pg {} {puts $::g}\np')
f('globalr','global',"set z 1\n@ g\nset g 5\nputs $z\nincr g\npg",'set g 1\nproc pg {} {puts $::g}\np')
f('variable','variable',"@ g 7\nset g 5\npg",'set g 1\nproc pg {} {puts $::g}\np')
f('infoex','info',"set n 41\nputs [@ exists n]"); f('infoloc','info',"set n 41\nputs [@ locals]")
f('vwait','trace',"set n 41\n@ variable n r cb"+N,'proc cb args {upvar 1 n x; set x 9}\np')
f('try','try',"set n 41\n@ {incr n} finally {incr n}"+N); f('lmap','lmap',"set n 41\n@ x {1 2} {incr n}"+N)
f('nseval','namespace',"set n 41\n@ upvar :: g n2\nset n2 6\npg",'set g 1\nproc pg {} {puts $::g}\np')
f('return','return',"set n 41\n@ $n",'puts [p]'); f('error','error',"set n 41\n@ x\nputs $n",'catch p r\nputs $r')
f('tailcall','tailcall',"set n 41\n@ puts $n\nputs no")
f('lsort','lsort',"set n 41\nputs [@ -unique [list $n [incr n]]]"+N)
# nested
for i,b,b2 in [('incr','incr','n'),('append','append','n x'),('lappend','lappend','n x'),('setw','set','n 5'),('regexp','regexp','b abc n'),('regexpmiss','regexp','q abc n'),
 ('scan','scan','7 %d n'),('regsub','regsub','b abc X n'),('lassign','lassign','{7 8} n m'),('binscan','binary','scan ABC a1 n'),('unset','unset','n'),
 ('catch','catch','{incr n}'),('catchset','catch','{set n 5}'),('catcherr','catch','{error x; set n 5}'),('catchvar','catch','{error x} n'),('eval','eval','{incr n}'),('evalset','eval','{set n 5}'),('evals','eval','set n 5'),('uplevel0','uplevel','0 {set n 5}'),
 ('if','if','1 {set n 5}'),('foreach','foreach','x {1 2} {incr n}'),('foreachv','foreach','n {1 2} {}'),('while','while','{$n<50} {incr n}'),('lmap','lmap','x {1 2} {incr n}'),('switch','switch','a {a {set n 5}}'),
 ('expr','expr','{[incr n]}'),('exprset','expr','{[set n 5]}'),('exprskip','expr','{$n || [set n 5]}'),('exprinc','expr','{[clock seconds]<0 && [incr n]}'),('subst','subst','{$n[incr n]}'),('try','try','{set n 5}'),('time','time','{set n 5}')]:
    S="set n 41\n"
    pr="puts x[string length" ; w=f"[@ {b2}]"
    if i=='time': w=f"[string range [@ {b2}] 0 -1]"
    ex="\nputs [info exists n]" if i=='unset' else N
    f('n-'+i,b,S+f"puts {w}"+ex); f('a-'+i,b,S+f"set r {w}\nputs $r"+ex); f('c-'+i,b,S+"if {[string length "+w+"] > 0} {puts y}"+ex)
# computed names
for i,b,b2 in [('incr','incr','$v'),('incr2','incr','$v 2'),('append','append','$v x'),('set1','set','$v'),('set2','set','$v 5'),('unset','unset','$v'),('info','info','exists $v'),('regexp','regexp','b abc $v'),('lassign','lassign','{7 8} $v m'),('catchv','catch','{error x} $v'),
 ('arr','array','set $v {a 5}'),('eval','eval','incr $v'),('evalq','eval','"incr $v"'),('subst','subst','"\\$$v"'),('upl','uplevel','0 incr $v'),('dict','dict','set $v a 1'),('dictget','dict','incr $v a'),('foreach','foreach','$v {1 2} {}'),('locals','info','locals'),('if','if','1 "incr $v"'),('catchq','catch','"incr $v"'),('expr','expr','"\\$$v"')]:
    if i=='unset': tail="\nputs [info exists n]"
    elif i in('arr',): tail="\nputs [array get n]"
    else: tail=N
    st="set k 1\n" if i=='arr' else ("set n {a 41}\n" if i.startswith('dict') else "set n 41\n")
    f('vn-'+i,b,st+f"puts [@ {b2}]"+tail,'p n','v'); f('vd-'+i,b,st+f"@ {b2}"+tail,'p n','v'); f('vo-'+i,b,st+f"puts [@ {b2}]",'p n','v'); f('vc-'+i,b,st+f"if {{[string length [@ {b2}]]>1}} {{puts y}}",'p n','v')
V={'plain':lambda b:('',b,''),
 'ren':lambda b:(f'rename {b} zz','zz',f''),
 'ren2':lambda b:(f'rename {b} yy\nrename yy zz','zz',''),
 'ali':lambda b:(f'interp alias {{}} zz {{}} {b}','zz',''),
 'late':lambda b:('','zz',f'interp alias {{}} zz {{}} {b}'),
 'lren2':lambda b:('','zz',f'rename {b} yy\nrename yy zz'),
 'shadow':lambda b:(f'rename llength ll\ninterp alias {{}} llength {{}} {b}','llength',''),
 'lshadow':lambda b:('','lindex',f'rename lindex ll\ninterp alias {{}} lindex {{}} {b}'),
 'inc':lambda b:(f'rename append ll\ninterp alias {{}} append {{}} {b}','append','')}
for x in out.glob('*.tcl'): x.unlink()
k=0
import re
for i,b,body,call,params in F:
    for v,mk in V.items():
        pre,name,late=mk(b)
        uses_elsewhere=re.search(r'(?<![\w$@-])'+re.escape(b)+r'(?![\w-])',body.replace('@','')) or b in ('set','proc','info','upvar','global')
        if v in('ren','ren2','lren2') and uses_elsewhere: 
            pre=pre+(f'\ninterp alias {{}} {b} {{}} zz' if v!='lren2' else ''); late=late+(f'\ninterp alias {{}} {b} {{}} zz' if v=='lren2' else '')
        if v=='inc' and (b=='append' or 'append' in body): continue
        t="\n".join(x for x in [pre,f"proc p {{{params}}} {{"]+["    "+l for l in body.replace('@',name).split("\n")]+["}",late,call] if x)+"\n"
        (out/f"{i}.{v}.tcl").write_text(t); k+=1
print(k)
