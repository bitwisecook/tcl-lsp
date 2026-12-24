from b import *
P=[]
H="namespace eval ::ns {variable x 1}\n"
for al in ['puts [catch {@}]','if {[catch {@} e]} {puts $e}','if {[catch {@}]} return','set r [@]','catch {@}','puts [@]','eval {@}','if {[@] ne {}} {}','uplevel 0 {@}','time {@}','switch a {a {@}}','incr z [catch {@}]','set z [expr {[catch {@}]}]','while {[catch {@}]} {break}','return -code ok [@]','lappend z [if 1 {@}]','try {@} finally {}','set r [try {@} on error {} {}]','@','foreach q [@] {}','if {![catch {@}]} {incr m; puts $m}']:
  for src,n in [('a($i)','a(x)'),('::ns::$i','::ns::x'),('$i','x'),('a(x)','a(x)'),('::ns::x','::ns::x')]:
    for t in ['set m 5; puts $%s','incr m; puts $%s','puts $m; set %s 7; puts $m','set m 5; set %s 7; puts $m','if {[info exists m]} {puts yes} else {puts no}','unset m; puts [info exists %s]']:
      A=al.replace('@',f'upvar 0 {src} m'); u=t.replace('%s',n)
      P.append((H+f'proc p {{i}} {{\nset z 1\nset {n} 41\n{A}\n{u}\n}}\np x\n','8.6'))
r=campaign(P); print(summary(r)); pickle.dump(r,open('n.pk','wb'))
c=Counter()
for x in r:
    l=x['src'].split('\n'); k=''.join('.' if ok(x,b) else 'X' for b in x['res'])
    if k[0]=='X': c[k,l[4],]+=1
    
for k,v in sorted(c.items()): print(v,k)
for x in r:
    a=set(x['dg']['k9'])-set(x['dg']['k7'])
    if a: print(a,x['src'].split('\n')[3:6])
