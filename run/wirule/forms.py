import subprocess,os,re,sys
d='/tmp/r/m11/k';os.makedirs(d,exist_ok=True)
A={ # name: (dialect, text, want W210 on)
'rule-later-event':('f5-irules','when HTTP_REQUEST {\n after 9 { log local0. $v }\n}\nwhen HTTP_RESPONSE {\n set v 1\n}\n','?'),
'rule-early-event':('f5-irules','when CLIENT_ACCEPTED {\n set v 1\n}\nwhen HTTP_REQUEST {\n after 9 { log local0. $v }\n}\n',''),
'rule-set-in-after':('f5-irules','when CLIENT_ACCEPTED {\n after 9 { set v 1 }\n}\nwhen HTTP_REQUEST {\n after 99 { log local0. $v }\n}\n','?'),
'rule-nobody':('f5-irules','when HTTP_REQUEST {\n after 9 { log local0. $v }\n}\nwhen HTTP_RESPONSE {\n set w 1\n}\n','v'),
'rule-proc':('f5-irules','proc f {a} {\n set v 1\n}\nwhen HTTP_REQUEST {\n after 9 { log local0. $v }\n}\n','v'),
'rule-plain-nobody':('f5-irules','when HTTP_REQUEST {\n log local0. $v\n}\n','v'),
'rule-static':('f5-irules','when RULE_INIT {\n set static::v 1\n}\nwhen HTTP_REQUEST {\n after 9 { log local0. $static::v }\n}\n',''),
'tcl-after':('tcl8.6','after 9 {puts $v}\nvwait z\n','v'),
'tcl-after-proc':('tcl8.6','proc f {} {set v 1}\nafter 9 {puts $v}\nvwait z\n','v'),
'tcl-after-snit':('tcl8.6','package require snit\nsnit::type t {}\nsnit::method t m {} {set v 1}\nafter 9 {puts $v}\nvwait z\n','v'),
'tcl-after-macro':('tcl8.6','package require snit\nsnit::macro m {} {set v 1}\nafter 9 {puts $v}\nvwait z\n','v'),
'tcl-after-oo':('tcl8.6','oo::class create C {method m {} {set v 1}}\nafter 9 {puts $v}\nvwait z\n','v'),
'tcl-snit-global':('tcl8.6','package require snit\nsnit::type t {}\nsnit::method t m {} {global v; set v 1}\nafter 9 {puts $v}\nvwait z\n',''),
'tcl-macro-global':('tcl8.6','package require snit\nset v 1\nsnit::macro m {} {global v; puts $v}\n',''),
'tcl-eval-after-macro':('tcl8.6','package require snit\nsnit::macro m {} {set v 1}\neval {puts $v}\n','v'),
}
for k,(l,t,w) in A.items():open(f'{d}/{k}.tcl','w').write(t)
B=sys.argv[1:];print('%-22s'%'',*['%-6s'%b for b in B],'want')
for k,(l,t,w) in A.items():
    r=[]
    for b in B:
        o=subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect',l,f'{d}/{k}.tcl'],capture_output=True,text=True).stdout
        r.append(','.join(sorted(set(re.findall(r"W210 +Variable '([^']*)'",o)))) or '-')
    print('%-22s'%k,*['%-6s'%x for x in r],w or '-')
