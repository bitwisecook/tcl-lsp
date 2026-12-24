from b import *
P=[]
for s in ['foreach $v [set v u] {}','foreach $v {1 2} [set v u] {3 4} {}','foreach $v {1 2} q [set v u] {}','foreach q $v r [set v u] {}','foreach q 1 $v [set v u] {}','lmap $v [set v u] {}','dict for "$v q" [set v {a b}] {}','dict map "$v q" [set v {a b}] {}','try {error a} on error $v {} on ok [set v u] {}','try {error a} trap $v {} {} on error [set v u] {}','try {error a} trap $v [set v u] {} on error {} {}','try {error a} trap [set v u] {} {} on error $v {}','try {error a} on error [set v u] {} on ok $v {}','foreach [set v u] 1 $v 2 {}','foreach "$v[set v u]" 1 {}','foreach "[set v u]$v" 1 {}','foreach $v[set v u] {1} {}','try {error a} on error $v[set v u] {}','foreach $v [list [incr v]] {}','foreach $v [gets $fd v] {}','foreach $v [lassign {1 2} v] {}','foreach $v [unset v] {}','foreach $v [catch {set v 3}] {}','foreach $v [hh] {}','array for "$v q" [set v arr] {}','foreachLine $v [set v /etc/hostname] {}']:
  for t in ['puts $v','puts [info exists v]','set v 9; puts $v','puts "$n $u"','']:
    for init in ['set v n']:
      ver='9.0' if 'array for' in s or 'Line' in s else '8.6'
      B=f'set n 41\nset u 30\narray set arr {{1 2}}\nset fd [open /etc/hostname]\n{init}\n{s}\n{t}\nputs end\n'
      if '$fd' not in s: B=B.replace('set fd [open /etc/hostname]\n','')
      if 'arr' not in s: B=B.replace('array set arr {1 2}\n','')
      H='proc hh {} {upvar 1 v z; set z u; return 1}\n' if 'hh' in s else ''
      P.append((H+B,ver)); P.append((H+'proc p {} {\n'+B+'}\np\n',ver))
r=campaign(P); print(summary(r))
c={}
for x in r:
    k=''.join('.' if ok(x,b) else 'X' for b in x['res'])
    if k[0]=='X': 
        l=x['src'].split('\n'); key=(k,[y for y in l if any(z in y for z in('foreach','try','lmap','dict','array for'))][0]); c.setdefault(key,[]).append(x)
for k,v in sorted(c.items()): print(len(v),k)
seen=0
for k,v in sorted(c.items()):
    if k[0] in('X...','X..X','X.XX','X.X.') and seen<4: seen+=1; sh(v[0])
for x in r:
    a,k=set(x['dg']['k9']),set(x['dg']['k7'])
    if a-k: print(a-k,x['src'].replace('\n','; '))
