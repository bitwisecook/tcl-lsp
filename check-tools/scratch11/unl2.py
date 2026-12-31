exec(open('/tmp/r/unl.py').read().split("A='proc work")[0])
L='source [file join [file dirname [info script]] h.tcl]\n'
H='proc setcnt {} {set ::cnt 5}\n';B='set cnt 3\n'+L+'setcnt\nputs $cnt\n'
P={'one':({'h.tcl':H,'b.tcl':B},['b.tcl'],'cnt','b.tcl'),'two':({'h.tcl':H,'b.tcl':B,'a.tcl':L+'puts x\n'},['b.tcl','a.tcl'],'cnt','b.tcl'),
'after':({'h.tcl':H,'b.tcl':L+'set cnt 3\nsetcnt\nputs $cnt\n','a.tcl':L+'puts x\n'},['b.tcl','a.tcl'],'cnt','b.tcl'),
'catch':({'h.tcl':H,'b.tcl':'set cnt 3\n'+L+'catch {setcnt\nputs $cnt}\n'},['b.tcl'],'cnt','b.tcl'),
'get':({'h.tcl':'proc getcnt {} {return $::cnt}\n','b.tcl':'set cnt 3\n'+L+'puts [getcnt]\n'},['b.tcl'],'cnt','b.tcl'),
'varpath':({'h.tcl':H,'b.tcl':'set cnt 3\nset hh h.tcl\nsource [file join [file dirname [info script]] $hh]\nsetcnt\nputs $cnt\n'},['b.tcl'],'cnt','b.tcl'),
'proc':({'h.tcl':'proc go {} {return [work]}\n','b.tcl':L+'proc work {} {return 1}\nputs [go]\n','a.tcl':L+'proc work {} {return 2}\nputs [go]\n'},['a.tcl','b.tcl'],'work','b.tcl'),
'reg':({'h.tcl':'proc reg n {lappend ::r $n}\nproc rr {} {foreach n $::r {puts [$n]}}\n','b.tcl':L+'proc work {} {return 1}\nreg work\nrr\n','a.tcl':L+'proc work {} {return 2}\nreg work\nrr\n'},['a.tcl','b.tcl'],'work','b.tcl'),
'regcall':({'h.tcl':'proc reg n {lappend ::r $n}\nproc rr {} {foreach n $::r {puts [$n]}}\nproc go {} {return [work]}\n','b.tcl':L+'proc work {} {return 1}\nputs [go]\n','a.tcl':L+'proc work {} {return 2}\nreg work\nrr\n'},['a.tcl','b.tcl'],'work','b.tcl')}
for k,(f,m,w,x) in P.items():
    b=g['runall'](f,m);assert not any(q[0] for q in b),b;print(k)
    for t in ['v227','p10z','f11a','f11b']:
        g['S']='/home/user/bin/tcl-lsp-server-'+t;r=g['rename'](f,[x],[w]);j=g['judge'](f,m,r,[w],b,{});print('  ',t,[(k2[2],j[k2],sorted({(e[0],e[1]+1) for e in r[k2][1]}) if r[k2][0]=='edits' else str(r[k2][1:])[60:170]) for k2 in j][:3] if t in('f11b','p10z') else [j[q] for q in j],flush=True)
