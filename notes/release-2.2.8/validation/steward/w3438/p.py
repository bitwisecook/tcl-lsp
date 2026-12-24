# procedures that reach a caller's variable by indirect means; replaced builtins and aliases; traces; self-redefinition; computed switch lists; unbraced elseif
import sys,importlib.util
sp=importlib.util.spec_from_file_location('q','../wtry/p.py');q=importlib.util.module_from_spec(sp);sp.loader.exec_module(q)
v=float(q.V);P={}
H={'plain':'upvar 1 $nm v; %s','evl':'eval [list upvar 1 $nm v]; %s','evs':'eval "upvar 1 $nm v"; %s','var':'set s [list upvar 1 $nm v]; eval $s; %s','ul0':'uplevel 0 [list upvar 1 $nm v]; %s','ul1':'uplevel 1 [list %i $nm]; return 0','ulq':'uplevel "%i $nm"; return 0','cnm':'set c upvar; $c 1 $nm v; %s','if':'if {$nm ne ""} {upvar 1 $nm v}; %s','lvl':'set l 1; upvar $l $nm v; %s','lvh':'upvar #[expr {[info level]-1}] $nm v; %s','cat':'catch {upvar 1 $nm v}; %s','two':'hop $nm','fe':'foreach x $nm {upvar 1 $x v}; %s','sw':'switch a {a {upvar 1 $nm v}}; %s','sub':'subst {[upvar 1 $nm v]}; %s'}
if v>=8.5: H['exp']='upvar 1 {*}[list $nm v]; %s'
if v>=8.6: H['app']='apply {{n} {upvar 2 $n v; %s}} $nm'
ACT={'inc':('incr v','incr'),'rd':('return $v','set'),'un':('unset v; return 1','unset'),'ap':('append v 1; return 5','append'),'ex':('info exists v','info exists')}
U={'cond':'set x 9; if {[bump x] > 3} {puts [info exists x]} else {puts e}; puts [catch {set x}]','asg':'set x 9; set y [bump x]; puts $y; catch {puts $x}','stm':'set x 9; bump x; catch {puts $x}; return [info exists x]','dead':'set x 9; bump x; return k','cn':'set x 9; set n x; puts [bump $n]','arg':'set x 9; puts [list [bump x] [catch {set x}]]','ow':'set x 9; bump x; set x 2; puts $x','wh':'set x 1; set k 0; while {[bump x] < 3 && [incr k 1] < 4} {puts k}; catch {puts $x}','late':'set x 9; if {[bump x] > 3} {catch {puts $x}}; return z','ar':'set a(1) 9; puts [bump a(1)]; catch {puts $a(1)}','un':'set x 9; set y $x; puts [bump y]; puts $x[info exists y]'}
for h,a in H.items():
  for k,(b,i) in ACT.items():
    for u,c in U.items():
      P[f'U.{h}.{k}.{u}']='proc hop {nm} {upvar 2 $nm v; '+b+'}\nproc bump {nm} {'+a.replace('%s',b).replace('%i',i)+'}\nproc p {} {'+c+'}\nputs [catch {p} m]:$m\n'
RP={'proc':'proc %b args {return X$args}','ren':'rename %b old_%b; proc %b args {return X$args}','ali':'interp alias {} %b {} mine','alc':'if {[clock seconds] > 0} {interp alias {} %b {} mine} else {interp alias {} %b {} list}','evp':'eval {proc %b args {return E}}','nsp':'namespace eval :: {proc %b args {return N}}','cmp':'set nm %b; proc $nm args {return C}','inv':'proc mk {n} {proc ::$n args {return K}}; mk %b','ic':'interp create %b','un':'rename %b {}'}
if v>=8.6: RP['coro']='proc gen {args} {set a [yield]; while 1 {set a [yield "co:$a"]}}; coroutine %b gen'
for r,a in RP.items():
  for b,c in {'llength':'llength abc','lindex':'lindex {a b} 0','string':'string length abc','join':'join {a b} -','lrange':'lrange {a b c} 0 1','concat':'concat a b','format':'format %d 5','split':'split a.b .'}.items():
    for w,z in {'t':'puts [catch {%c} m]:$m','p':'proc p {} {set r [%c]; return $r}\nputs [catch {p} m]:$m','if':'proc p {} {if {[%c] eq "3"} {return y}; return n}\nputs [catch {p} m]:$m','fe':'proc p {} {foreach q [%c] {lappend r $q}; return $r}\nputs [catch {p} m]:$m'}.items():
      P[f'R.{r}.{b}.{w}']='proc mine args {return M$args}\n'+a.replace('%b',b)+'\n'+z.replace('%c',c)+'\n'
TR={'dir':'trace add variable ::g %k cb','ul':'uplevel #0 [list trace add variable g %k cb]','hlp':'proc inst {n k} {uplevel #0 [list trace add variable $n $k cb]}; inst g %k','hl2':'proc inst {n k} {upvar #0 $n x; trace add variable x $k cb}; inst g %k','evs':'set s {trace add variable g %k cb}; eval $s','ns':'namespace eval foo {trace add variable ::g %k cb}','old':'trace variable ::g %o cb'}
if v>=8.4:
  for t,a in TR.items():
    for k,o in (('write','w'),('read','r'),('unset','u')):
      for u,c in {'t':'set g 9\nputs $g\nputs $::k','p':'proc p {} {global g; set g 9; puts $g; set g 3; return $g$::k}\nputs [catch {p} m]:$m','un':'set g 9\nunset g\nputs $::k','lp':'foreach i {1 2} {set g $i}\nputs $g$::k','fold':'set g 9\nif {$g == 9} {puts same} else {puts diff}\nputs $::k'}.items():
        P[f'T.{t}.{k}.{u}']='set k 0\nproc cb args {incr ::k; if {[lindex $args 2] in {write w}} {set ::g 5}}\n'.replace('[lindex $args 2] in {write w}','[string match w* [lindex $args 2]]')+'set g 1\n'+a.replace('%k',k).replace('%o',o)+'\n'+c+'\n'
  XC={'enter':'enter','leave':'leave','es':'enterstep'}
  for x,k in XC.items():
    for h,a in {'d':'trace add execution sq %k cb','u':'uplevel #0 [list trace add execution sq %k cb]','h':'proc inst {n} {trace add execution $n %k cb}; inst sq','c':'trace add command sq rename cb; trace add execution sq %k cb'}.items():
      for u,c in {'p':'puts [sq 3]\nputs $k','pr':'proc p {} {set r [sq 3]; return $r$::k}\nputs [p]','dd':'proc p {} {set r [sq 3]; return $::k}\nputs [p]','ig':'sq 2\nputs $k','lp':'foreach i {1 2} {sq $i}\nputs $k'}.items():P[f'X.{x}.{h}.{u}']='set k 0\nproc cb args {incr ::k}\nproc sq x {return [expr {$x*$x}]}\n'+a.replace('%k',k)+'\n'+c+'\n'
SR={'ns':'proc [namespace current]::f {n} {return new$n}','lit':'proc f {n} {return new$n}','ev':'eval {proc f {n} {return new$n}}','v':'set c f; proc $c {n} {return new$n}','al':'interp alias {} f {} list','rn':'rename f oldf; proc f {n} {return new$n}','ul':'uplevel #0 {proc f {n} {return new$n}}','hl':'mk f','no':'set z 1','cond':'if {$n > 1} {proc f {n} {return new$n}}'}
for s,a in SR.items():
  for u,c in {'r':'%s; return [f $n]','r2':'if {$n > 5} {return big$n}; %s; return [f [expr {$n+1}]]','l':'if {$n > 5} {return big$n}; %s; f [expr {$n+1}]','c':'if {$n <= 5} {%s; return [f [expr {$n+1}]]}; return end$n'}.items():
    if s=='no' and u=='r':continue
    P[f'S.{s}.{u}']='proc mk {n} {proc ::$n {n} {return new$n}}\nproc ::f {n} {'+c.replace('%s',a)+'}\nputs [catch {f 1} m]:$m\n'
SW={'c':'switch a [concat $c]','l':'switch a [list a {puts hi}]','v':'switch a $c','q':'switch a "a {puts q$z}"','ld':'switch z [list a {puts no} default {puts d}]','lv':'switch a [list $k {puts lv}]','e':'switch -exact -- a [concat $c {b {puts b}}]','g':'switch -glob abc [list a* {puts g}]','j':'switch b [join {a {{puts a}} b {{puts b}}}]','p':'switch a [mk2]','ft':'switch a [list a - b {puts ft}]','r':'set r [switch a [list a {set y 5}]]; puts $r','n':'switch q $c; puts none'}
for s,a in SW.items():
  for u,c in {'t':'%s','p':'proc p {c k z} {%s; return e}\nputs [catch {p $c $k $z} m]:$m','lp':'foreach i {1 2} {%s}','ow':'proc p {c k z} {set y 1; %s; return $y}\nputs [catch {p $c $k $z} m]:$m'}.items():P[f'W.{s}.{u}']='set c {a {puts hi}}\nset k a\nset z 7\nproc mk2 {} {return {a {puts mk}}}\n'+c.replace('%s',a)+'\n'
EL={'inc':'[incr n]','v':'$n','e':'"$n == 1"','l':'[lk]','q':'$n==1','cat':'[catch {set ::zz 1}]','ex':'[info exists n]'}
for s,a in EL.items():
  for f in ('0','1','$t','[incr n]'):
    for u,c in {'a':'if {%f} {puts A$n} elseif %e {puts B$n} else {puts C$n}; puts $n','b':'if %e {puts A$n} elseif {%f} {puts B$n}; puts $n','c':'if {%f} {puts A} elseif {$n} {puts M; } elseif %e {puts B} else {puts C}; puts $n','d':'set m 3; if {%f} {set m 4} elseif %e {set m 5}; puts $m$n'}.items():P[f'E.{s}.{f}.{u}'.replace('$','v').replace('[incr n]','i')]='proc lk {} {puts lk; return 0}\nproc p {t} {set n 0; '+c.replace('%f',f).replace('%e',a)+'}\nputs [catch {p 0} m]:$m\nputs [catch {p 1} m]:$m\nputs [info exists zz]\n'
AL={'ie':'if {[clock seconds] > 0} {interp alias {} add {} incr} else {interp alias {} add {} append}','lp':'foreach t {append incr} {interp alias {} add {} $t}','two':'interp alias {} add {} append; interp alias {} add {} incr','un':'interp alias {} add {} incr; interp alias {} add {}; proc add {n} {upvar 1 $n v; append v z}','ar':'interp alias {} add {} append; interp alias {} add {} addv x','pr':'proc sel {} {interp alias {} add {} incr}; interp alias {} add {} append; sel','ca':'interp alias {} add {} append; catch {interp alias {} add {} incr}'}
for s,a in AL.items():
  for u,c in {'g':'set n 1; add n; puts $n','r':'set n 1; puts [add n]','f':'set n 1; add n; if {$n == 1} {puts same} else {puts diff}','l':'set n 1; foreach i {1 2} {add n}; puts $n'}.items():P[f'A.{s}.{u}']='proc addv {x n} {upvar 1 $n v; append v $x}\n'+a+'\nproc p {} {'+c+'}\nputs [catch {p} m]:$m\n'
q.P=P
if __name__=='__main__': exec(open('../wtry/p.py').read().split("if __name__=='__main__':")[1].replace('\n    ','\n').strip(),{**vars(q),'P':P,'f':q.f})
