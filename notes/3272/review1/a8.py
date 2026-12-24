from h2 import *
P=['set v n\ntry {error a} on error "q $v" {}\nputs ok\n','set v n; set w m\ntry {error a} on error "q $v" {}\nputs ok\n','set v n\ntry {error a} on error "q $v" {}\nputs [catch {set n} e]$e\n',
'set v n\ntry {error a} on error $v {}\nputs [catch {expr 1}]\n','set v n\ntry {error a} on error "q $v" {}\nputs [catch {expr 1}]\n','proc p {} {\nset v n\ntry {error a} on error "q $v" {}\nputs [catch {expr 1}]\n}\np\n','proc p {} {\nset v n\ntry {error a} on error [list $v] {}\nputs hi\n}\np\n','set v n\ntry {error a} on error [list $v] {}\nputs hi\n','set v n\nset w m\ntry {error a} on error [list $v] {}\nputs hi\n','set v n; set w m\ntry {error a} on error $v {}\nputs hi\n','proc p {} {set v n; set w m\ntry {error a} on error [list q $v] {}\nputs hi}\np\n','set v n; set w m\nforeach [list q $v] 1 {}\nputs hi\n','set v n; set w m\nforeach "q $v" 1 {}\nputs hi\n','set v n; set w m\ndict for "q $v" {1 2} {}\nputs hi\n','set v NONE; set w m\ntry {error a} trap "$v" {} {}\nputs hi\n','set v NONE; set w m\ntry {error a} trap [list $v] {} {}\nputs hi\n','set v n; set w m\ntry {puts a} on error "q $v" {}\nputs ok\n','set v n; set w m\ntry {puts a} on error "q $v" {} finally {puts b}\nputs ok\n']
for p in P:
    for v in('8.6',):
        k=hashlib.md5(p.encode()).hexdigest()[:9]; o=tcl(v,p,k); rs=[]
        for b in('v227','base','c7','d9','h5','i1','j1','k6'):
            s=opt(b,v,D+k+'.tcl')[1]; rs.append(b+(':ok' if tcl(v,s,k+b)==o else ':BAD'))
        print(repr(p),*rs)
