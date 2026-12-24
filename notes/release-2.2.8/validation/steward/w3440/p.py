# odd variable names in chains, file loops, reads before a set, \x in list elements, quoted switch lists, recursion that looks at the frame
import sys,importlib.util,os
sp=importlib.util.spec_from_file_location('q','../wtry/p.py');q=importlib.util.module_from_spec(sp);sp.loader.exec_module(q)
v=float(q.V);P={}
NM=['my var','a;b','a#','#a','a"b','x$y','x[y','a\\\\b','{}','','-x','é','a(1 2)','a( )','{a','n']
OPS={'app':'append %n 2; append %n 3','lap':'lappend %n 2; lappend %n {3 4}','inc':'incr %n 2; incr %n','mix':'append %n 0; incr %n','set2':'set %n 7; set %n 8','one':'append %n 2'}
for i,n in enumerate(NM):
  if n in('{a',): b='\\{a'
  elif n=='{}': b='\\{\\}'
  else: b='{'+n+'}'
  for o,x in OPS.items():
    for u,y in {'g':'puts [set %n]','no':'puts ok','ex':'puts [info exists %n]','two':'set z [set %n]; puts $z$z'}.items():
      s='proc f {} {set %n 1; '+x+'; '+y+'}\nputs [catch {f} m]:$m\n';P[f'N.{i}.{o}.{u}']=s.replace('%n',b)
      P[f'N.{i}.{o}.{u}.t']=('set %n 1\n'+x.replace('; ','\n')+'\n'+y.replace('; ','\n')+'\n').replace('%n',b)
C={'le0':'$p <= 0','ne':'$p ne "a"','one':'1','ex':'![info exists b]','cat':'[catch {set b}]'}
R={'ret':'return $b','puts':'puts $b','expr':'return [expr {$b + 1}]','cat':'return [catch {set b} m]$m','ie':'return [info exists b]','app':'append b x; return $b','lap':'lappend b x; return $b','str':'return "<$b>"','cmd':'return [string length $b]'}
A={'set':'set b 5; puts x','ife':'if {$p} {set b 5} else {set b 5}; puts x','loop':'foreach i {1 2} {set b 5}; puts $b','cat':'catch {set b 5}; puts $b','un':'set b 5; unset b','sw':'switch $p {a {set b 5} default {set b 5}}; puts $b'}
for c,x in C.items():
  for r,y in R.items():
    for a,z in A.items():
      P[f'B.{c}.{r}.{a}']='proc f {p} {if {'+x+'} {'+y+'}; '+z+'}\nputs [catch {f 0} m]:$m\nputs [catch {f 1} m]:$m\n'
      P[f'BL.{c}.{r}.{a}']='proc f {p} {foreach once {1 2} {if {'+x+' && $once == 1} {'+y.replace('return','set r')+'}; '+z+'}}\nputs [catch {f 0} m]:$m\nputs [catch {f 1} m]:$m\n'
H=['\\x20b','\\x0d\\x0aC','\\x61b','\\x4','\\xg','\\x123456','\\u0041b','\\u41','\\101b','\\60','\\x41','\\x','\\x0A0','\\xff','\\n\\x9a']
CX={'fe':'foreach e {a%hz} {puts [string length $e]}','li':'puts [string length [lindex {a%hz q} 0]]','ll':'set r {}; foreach e {a%h} {lappend r $e}; puts [string length $r]','sw':'switch -- "a%h" {a%h {puts same} default {puts diff}}','swq':'switch -- "a%h" "a%h {puts same} default {puts diff}"','re':'puts [regexp {^a%h$} "a%h"]','eq':'puts [expr {"a%h" eq "a%hb"}]','w':'puts [string length a%hb]','q':'puts [string length "a%hb"]','ex':'puts [string length [expr {"%hb"}]]','li2':'puts [llength {a%h b%hc}]','ls':'puts [string length [lindex [list a%hb] 0]]','sb':'puts [string length [subst {a%hb}]]','jn':'puts [string length [join {a%hb c} -]]','cs':'puts [string match {a%h*} "a%hb"]','spl':'puts [llength [split a%hb%h {%h}]]','map':'puts [string length [string map {%hb Q} "x%hby"]]','rg':'puts [regsub -all {%h} "a%hb" Z]' }
if v>=8.5: CX['dg']='puts [string length [dict get {k a%hb} k]]'
for i,h in enumerate(H):
  for c,x in CX.items():
    P[f'X.{c}.{i}']='proc p {} {'+x.replace('%h',h)+'}\nputs [catch {p} m]:$m\n';P[f'X.{c}.{i}.t']=x.replace('%h',h).replace('; ','\n')+'\n'
SW={'r':'puts \\[set long\\]','d':'puts \\$long','n':'puts \\[list \\[set long\\]\\]','w':'incr long; puts \\$long','br':'puts \\${long}','sub':'puts [set long]','s2':'set q \\[incr long\\]; puts \\$q\\$long','ev':'eval {puts \\$long}'}
for k,x in SW.items():
  for f,y in {'pl':'switch a "a {%s}"','ex':'switch -exact -- a "a {%s} default {puts d}"','ft':'switch a "a - b {%s}"','df':'switch z "a {puts n} default {%s}"','ars':'switch a a "%s"','gl':'switch -glob ab "a* {%s}"','if':'if 1 "%s"','ev':'eval "%s"','fe':'foreach i 1 "%s"','cat':'catch "%s"','nl':'switch a "\n a {%s}\n"','val':'set r [switch a "a {%s}"]'}.items():
    for a,z in {'e':'','ow':'; set long 5; puts $long','u':'; puts $long'}.items():P[f'S.{f}.{k}.{a}']='proc p {} {set long 1; '+y.replace('%s',x)+z+'}\nputs [catch {p} m]:$m\n'
LK={'ie':'if {[info exists k]} {puts has} else {puts none}','iev':'puts [llength [info vars]]','il':'puts [info level]','tl':'puts [::tcl::info::level]','ilo':'puts [info locals]','up':'look k','upl':'puts [lvl]','ev':'eval {puts [info exists k]}','ul':'uplevel 0 {puts [info exists k]}','cat':'catch {puts $k} m; puts $m','no':'puts $n','al':'al k','un':'unset -nocomplain k','ap':'append k x; puts $k','in':'incr zz; puts $zz' if v>=8.5 else 'append zz 1; puts $zz','fr':'puts [lindex [info level 0] 1]'}
if v>=8.6: LK.update({'oo':'c lv k','oov':'$o lv k','ool':'puts [c lev]','my':'puts [c lev2]'})
for k,x in LK.items():
  for f,y in {'a':'%s; if {$n == 0} {return done}; set k 1; return [f [expr {$n-1}]]','b':'if {$n == 0} {%s; return done}; set k 1; return [f [expr {$n-1}]]','c':'if {$n > 0} {set k 1; %s; return [f [expr {$n-1}]]} else {return e$n}','d':'%s; set k $n; if {$n < 1} {return [list $n]} ; f [expr {$n-1}]','e':'switch $n {0 {%s; return z} default {set k 2; return [f [expr {$n-1}]]}}','two':'if {$n == 0} {%s; return $a}; set k $a; return [f [expr {$n-1}] [expr {$a+$n}]]','tail':'if {$n == 0} {%s; return $n}; set k 3; tailcall f [expr {$n-1}]' if v>=8.6 else '%s; return'}.items():
    ar='{n {a 0}}' if f=='two' else '{n}'
    P[f'R.{k}.{f}']=('oo::class create C {method lv {v} {upvar 1 $v k; if {[info exists k]} {puts has} else {puts none}}; method lev {} {info level}; method lev2 {} {uplevel 1 {info level}}}\nC create c\n' if v>=8.6 else '')+'proc look {v} {upvar 1 $v k; puts [info exists k]}\nproc lvl {} {uplevel 1 {info level}}\ninterp alias {} al {} look\nproc f '+ar+' {'+('set o c; ' if v>=8.6 else '')+y.replace('%s',x)+'}\nputs [catch {f 3} m]:$m\n'
for k,x in {'inf':'return [f [expr {$n+1}]]','inf2':'f $n','inf3':'if {$n > 5} {f 1} else {f 9}','deep':'if {$n > 3000} {return ok}; return [f [expr {$n+1}]]','inf4':'set q $n; return [f $q]','inf5':'while {$n < 3} {incr n}; f 0'}.items():P[f'I.{k}']='proc f {n} {'+x+'}\nputs [catch {f 1} m]:[string range $m 0 30]\n'
if v>=9:
  for k,x in {'pl':'foreachLine line one.txt {puts $line}','acc':'foreachLine l one.txt {append r $l}; puts $r','ow':'set l 9; foreachLine l one.txt {}; puts $l','use':'foreachLine l one.txt {if {$l eq "hello"} {puts y} else {puts n}}','rf':'puts [readFile one.txt]','wf':'writeFile two.txt abc; puts [readFile two.txt]','arr':'foreachLine a(1) one.txt {puts $a(1)}','brk':'foreachLine l one.txt {break}; puts $l'}.items():P[f'L.{k}']='set h [open one.txt w]; puts $h hello; puts $h bye; close $h\nproc g {} {'+x+'}\nputs [catch {g} m]:$m\nfile delete one.txt two.txt\n'
q.P=P
exec(open('../wtry/p.py').read().split("if __name__=='__main__':")[1].replace('\n    ','\n').strip().replace('P.items()','P.items()'),{**vars(q),'P':P})
