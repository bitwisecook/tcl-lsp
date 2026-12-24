from h2 import *
P={'fe':'proc p {} {\nset v n\nforeach $v {1 2} {}\nset v 5\nputs $v$n\n}\np\n','try':'proc p {} {\nset v n\ntry {error a} on error $v {}\nset v 5\nputs $v$n\n}\np\n',
'incr':'proc p v {\nset n 41\nset i 1\nincr i [set $v]\nputs $i\n}\np n\n','incrw':'proc p v {\nset n 41\nset i 1\nincr i 1[foreach $v 77 {}]\nputs $n\n}\np n\n',
'condlit':'proc f {} {global n; set n 77}\nset n 41\nif {[catch {f}]} {puts e}\nputs "$n $n"\n','condlit2':'proc f {} {upvar #0 n m; set m 77}\nset n 41\nif {[catch {f}]} {puts e}\nputs "$n $n"\n',
'unsetg':'proc f v {unset ::$v}\nset n 41\nf n\nputs [info exists n]\ncatch {puts $n$n}\n','unsetglit':'proc f {} {unset ::n}\nset n 41\nf\nputs [info exists n]\ncatch {puts $n$n}\n',
'up0g':'proc f v {upvar 0 ::$v m; set m 77}\nset n 41\nf n\nputs $n\n','up0glit':'proc f v {upvar 0 ::n m; set m 77}\nset n 41\nf n\nputs $n\n','up0gproc':'proc f v {upvar 0 ::$v m; set m 77}\nproc g {} {global n\nset n 41\nf n\nputs $n}\ng\n',
'up0ns':'namespace eval a {variable n}\nproc a::f v {upvar 0 [namespace current]::$v m; set m 77}\nproc a::g {} {variable n\nset n 41\nf n\nputs $n}\na::g\n',
'own':'proc p {v} {\nglobal n\nset n 41\nupvar 0 ::$v m\nset m 5\nputs $n\n}\np n\n'}
for k,s in P.items():
    o=[]
    for v in ('8.4','8.5','8.6','9.0','9.1'):
        x=fast((s,v)); r=x[2] if x else 'TO'
        o.append(v+' '+('ok' if not r else f'{r[0]} {r[3]} new {r[4]} old {r[5]} 227 {r[8]}'))
    print(k,*(o if len(set(z[4:] for z in o))>1 else ['ALL',o[0]]),sep='\n   ')
