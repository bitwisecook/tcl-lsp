from h2 import *
P=['set v n; set w m\ntry {error a} on error "q $v" {}\nputs [if 1 {set $v 5}]\n','set v n\ntry {error a} on error "q $v" {}\nputs [if 1 {set $v 5}]\n','set v n\ntry {error a} on error $v {}\nputs [if 1 {set $v 5}]\n','set v n\ntry {error a} on error [list $v] {}\nputs [if 1 {set $v 5}]\n','set v n\ntry {error a} on error [list $v] {}\nputs [catch {foo} e]\n','set names n\ntry {error a} on error [lindex $names 0] {}\nputs [catch {p m n} e]\n','set names n\ntry {error a} on error [lindex $names 0] {}\nputs [catch {p m n} e]:$e\n','set names n; set l 1\ntry {error a} on error [lindex $names 0] {}\nputs [catch {foo m n} e]:$e\n','proc p {} {\nset v n; set l 1\ntry {error a} on error [list $v] {}\nputs [catch {foo m n} e]:$e\n}\np\n','proc p {} {\nset v n; set l 1\ntry {error a} on error [list $v] {}\nfoo $l\n}\nproc foo x {puts $x}\np\n','proc p {} {\nset v n; set l 1\ntry {error a} on error [list $v] {}\nset $l 5\n}\np\n','set v n; set l 1\ntry {error a} on error [list $v] {}\nset $l 5\n','set v n\ntry {error a} on error "q $v" {}\nset $q 5\n','set v n\nforeach [list $v q] a {}\nputs [if 1 {set $n 5}]\n']
for p in P:
    for v in('8.6',):
        k=hashlib.md5(p.encode()).hexdigest()[:9]; o=tcl(v,p,k); rs=[]
        for b in('v227','base','c7','d9','h5','i1','j1','k6'):
            s=opt(b,v,D+k+'.tcl')[1]; rs.append(b+(':ok' if tcl(v,s,k+b)==o else ':BAD'))
        print(repr(p),*rs)
