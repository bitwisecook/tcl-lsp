import subprocess
S='../../bin/tcl-3522'
T={'finally':'try {%s} finally {%s}','onerr':'try {%s; error x} on error {} {%s}','onok':'try {%s} on ok {} {%s}','catch':'catch {%s}; %s','if':'if {$c} {%s}; %s','plain':'%s; %s','fe':'foreach q {1 2} {%s}; %s','while':'while {[incr i] < 3} {%s}; %s','eval':'eval {%s}; %s','tryfin2':'try {if {$c} {%s}} finally {%s}','nested':'try {try {%s} finally {%s}} finally {puts f}'}
B={'inc':'incr z','app':'append z q','lap':'lappend z q','incp':'incr z; puts $z','gi':'incr z $c','set':'set y $z'}
F={'nset':'puts [set z 9]','ninc':'puts [incr z]','nlset':'set m [set z 9]','set':'set z 9','if':'if {[set z 9]} {puts t}','lapp':'puts [lappend z e]','app':'puts [append z e]','cond':'if {[incr z] > 2} {puts big}','uns':'unset z','las':'puts [lassign {7 8} z]'}
for t,x in T.items():
  l=[]
  for b,y in B.items():
    for f,w in F.items():
      s=f'proc p {{c}} {{set i 0; set z 0; {x%(y,w)}}}\nputs [catch {{p 1}} m]$m\n';open('g.tcl','w').write(s)
      r=lambda p:(lambda q:(q.stdout,q.stderr))(subprocess.run(['tclsh8.6',p],capture_output=True,text=True))
      o=r('g.tcl');open('go.tcl','w').write(subprocess.run([S,'opt','--profile','full','--dialect','tcl8.6','g.tcl'],capture_output=True,text=True).stdout)
      if r('go.tcl')!=o:l.append(b+'.'+f)
  print(t,len(l),l)
