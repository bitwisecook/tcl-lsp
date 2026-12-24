from drv import *
A=S('../srv-rust');B=S('./srvB')
def c(t,**k):
    a,b=comp(A,t,**k),comp(B,t,**k)
    print('%-5s %-5s %s'%(a,b,'<<<' if a!=b else '   '),repr(t)[:230])
T='\nset c [string le abc]\n'
print('--- should be OFFERED (T)')
for x in ['namespace eval m {proc string {a b} {}}','namespace eval ::m {proc string {a b} {}\nproc q {} {string x}}\nputs [::m::string 1 2]',
'proc m::string {a b} {}','proc ::m::string {a b} {}','# proc string {a b} {}','# rename string foo','puts "proc string is defined"','puts {rename string to foo}','puts "do not rename string foo"',
'set help {\n rename string newname\n}','set d {proc string body x}','set d [dict create proc string]','namespace eval m {namespace export string}','namespace export string','namespace eval m {namespace ensemble create -map {string ::m::s}}',
'namespace ensemble create -command m -subcommands {string}','oo::class create C {method string {a} {}}','oo::define C {method string {a} {}}','oo::class create C {forward string foo}','oo::define C method string {} {}',
'package require snit\nsnit::type T {\n method string {a} {}\n option -x\n proc string {a} {}\n}','package require snit\nsnit::type T {\n typemethod string {a} {}\n}','package require Itcl\nitcl::class T {\n method string {a} {}\n proc string {a} {}\n}',
'package require Itcl\nitcl::body T::string {a} {}','interp create string','interp create string\nstring eval {}','interp alias $i string {} foo','interp alias slave string {} foo','interp alias {} foo {} string','$i eval {proc string {} {}}','interp eval slave {proc string {} {}}','interp eval slave {rename string {}}',
'button .b -text string -command {rename foo string2}','proc f {proc string x} {}','switch $x {\n proc {string foo}\n rename {string x}\n}','switch $x {\n rename string\n proc {foo}\n}','foreach {proc string body} $l {}','array set a {proc string rename string}',
'rename foo m::string','namespace import m::string','namespace eval m {namespace import ::n::string}','namespace eval m {namespace import ::string::*}','proc foo {} {return "rename string"}','if {$x eq "rename string {}"} {}','variable doc "proc string"',
'coroutine string foo','test foo-1 {rename string {}} {} {}','test foo-1 {proc string test} -body {set x 1}','namespace delete string','namespace delete ::string','namespace eval string {}','namespace eval string {proc foo {} {}}','package provide string 1.0','oo::class create string','oo::class create m::string','oo::object create string','unset string','load string','set l [list rename string foo]','lappend cmds [list proc string {} {}]',
'puts "usage: proc string args body"','# {\nproc string2 {} {}','proc string_x {} {}','proc {string x} {} {}','rename $x string','rename string$x {}','trace add execution string enter foo','rename string {}; rename foo string','proc strin\\g {} {}']:
    c(x+T)
A.kill();B.kill()
