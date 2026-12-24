from b import *
P=[]
for al in ['upvar 0 a($i) m','catch {upvar 0 a($i) m}','upvar 0 a(x) m','if 1 {upvar 0 a($i) m}']:
  for w in ['incr m','set m 5','lappend m 1','foreach m 3 {}','gets $f m','catch {set m 5}']:
    for t in ['if {[info exists a(x)]} {puts $a(x)} else {puts no}','puts [info exists a(x)]','puts [info exists a]','puts [array exists a]','puts [array size a]','puts [catch {puts $a(x)}]','if {![info exists a(x)]} {set a(x) 0}; puts $a(x)','unset a(x)','unset a; puts [info exists m]','incr a(x); puts $m','puts [array names a]','append a(x) q; puts $m','puts [lindex [array get a] 1]','foreach k [array names a] {puts $a($k)}']:
      P.append((f'proc p {{i}} {{\nset f [open /etc/hostname]\n{al}\n{w}\n{t}\nputs end\n}}\np x\n'.replace('set f [open /etc/hostname]\n','' if '$f' not in w else 'set f [open /etc/hostname]\n'),'8.6'))
for q in ['::ns::$i','[namespace current]::$i','::$i']:
  n={'::ns::$i':'::ns::x','[namespace current]::$i':'::x','::$i':'::x'}[q]
  for w in ['incr m','set m 5','unset -nocomplain m','set m 5; set m 6']:
    for pre in ['','set '+n+' 1\n']:
     for t in ['if {[info exists @]} {puts $@} else {puts no}','incr @; puts $m','puts [catch {puts $@}]','if {![info exists @]} {set @ 0}; puts $@','global x; puts [info exists x]','global x; incr x; puts $m$x','variable x; puts [info exists x]; set x 4; puts $m','set @ 3; puts $m; set @ 4']:
      P.append((f'namespace eval ns {{}}\nproc p {{i}} {{\n{pre}upvar 0 {q} m\n{w}\n{t}\nputs end\n}}\np x\n'.replace('@',n),'8.6'))
r=campaign(P); print(summary(r))
c=Counter()
for x in r:
    k=''.join('.' if ok(x,b) else 'X' for b in x['res'])
    if k[0]=='X': print(k,x['src'].replace('\n','; '),x['o'][:2],x['res']['k9'][1][:2])
