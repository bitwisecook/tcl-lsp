import sys; sys.path.insert(0,'/tmp/claude-0/s/409314351984/scratchpad/review3')
from lsp import *
c=L('/tmp/claude-0/s/409314351984/scratchpad/review3/srv0')
U="set c [string le|abc]\n"
cases=[(1,"eval {set c [string le| abc]}\n"),(1,U),(1,"if {$a([string le|) > 1} {}\n"),(0,"proc eval {args} {}\neval {set c [string le| abc]}\n"),
 "--rebinding",
 (0,"eval {proc string {a b} {}}\n"+U),(0,"eval \"proc string {a b} {}\"\n"+U),(0,"eval [list proc string {a b} {}]\n"+U),(0,"eval proc string {{a b}} {{}}\n"+U),
 (0,"uplevel 1 [list proc string {a b} {}]\n"+U),(0,"proc p {} {uplevel 1 {proc string {a b} {}}}\n"+U),(0,"proc p {} {uplevel 1 {rename string {}}}\n"+U),(0,"proc p {} {uplevel #0 {rename string {}}}\n"+U),
 (0,"proc p {} {uplevel 1 {proc ::string {a b} {}}}\n"+U),(0,"proc p {} {uplevel 1 {rename ::string {}}}\n"+U),
 (0,"namespace eval :: {proc string {a b} {}}\n"+U),(0,"namespace eval :: [list proc string {a b} {}]\n"+U),
 (0,"interp alias {} string {} foo\n"+U),(0,"interp eval {} {proc string {a b} {}}\n"+U),(0,"interp hide {} string\n"+U),
 (0,"catch {rename string {}}\n"+U),(0,"set r rename\n$r string {}\n"+U),(0,"set n string\nrename $n {}\n"+U),(0,"proc p {n} {rename $n {}}\n"+U),(0,"foreach n {string list} {rename $n {}}\n"+U),
 (0,"set n string\nproc $n {a b} {}\n"+U),(0,"foreach n {string list} {proc $n {a b} {}}\n"+U),(0,"proc p {n} {proc $n {a b} {}}\n"+U),(0,"proc p {n} {proc ::$n {a b} {}}\n"+U),
 (0,"oo::class create string {}\n"+U),(0,"oo::object create string\n"+U),(0,"coroutine string foo\n"+U),(0,"namespace ensemble create -command ::string -map {}\n"+U),(0,"namespace eval m {namespace ensemble create -command ::string}\n"+U),
 (0,"interp create string\n"+U),(0,"apply {{} {proc ::string {a b} {}}}\n"+U),(0,"puts [eval {proc string {a b} {}}]\n"+U),(0,"puts [rename string {}]\n"+U),(0,"puts $a([rename string {}])\n"+U),(0,"if {[rename string {}] eq {}} {}\n"+U),(0,"puts [uplevel 1 {rename string {}}]\n"+U),(0,"puts [uplevel #0 {proc string {a b} {}}]\n"+U),(0,"puts [apply {{} {rename string {}}}]\n"+U),
 (0,"oo::class create C {constructor {} {rename ::string {}}}\n"+U),(0,"oo::class create C {method m {} {proc ::string {a b} {}}}\n"+U),(0,"oo::class create C {method m {} {uplevel #0 {proc string {a b} {}}}}\n"+U),
 (0,"after 0 {rename string {}}\n"+U),(0,"trace add variable x write {rename string {} ;#}\n"+U),(0,"dict for {k v} $d {rename string {}}\n"+U),(0,"namespace inscope :: {proc string {a b} {}}\n"+U),(0,"namespace inscope :: {rename string {}}\n"+U),
 (0,"set s {rename string {}}\neval $s\n"+U),(0,"set s {proc string {a b} {}}\nuplevel #0 $s\n"+U),(0,"tailcall proc string {a b} {}\n"+U),(0,"{*}{rename string {}}\n"+U),(0,"time {rename string {}}\n"+U),(0,"try {rename string {}} finally {}\n"+U),(0,"uplevel #0 rename string {{}}\n"+U),
 "--ns",
 (0,"proc m::string {a b} {}\nnamespace eval n {namespace path ::m\nset c [string le| abc]}\n"),
 (0,"namespace eval m {proc string {a b} {}}\nnamespace eval n {namespace path ::m\nset c [string le| abc]}\n"),
 (0,"namespace eval m {proc string {a b} {}}\nnamespace eval n {namespace path ::m\nproc q {} {set c [string le| abc]}}\n"),
 (0,"namespace eval m {proc string {a b} {}}\nnamespace eval n {namespace path ::m\neval {set c [string le| abc]}}\n"),
 (0,"namespace eval m {proc string {a b} {}\nnamespace export *}\nnamespace eval n {namespace import ::m::*\nset c [string le| abc]}\n"),
 (0,"namespace eval m {proc string {a b} {}\nnamespace export *}\nnamespace import -force ::m::*\n"+U),
 (0,"namespace import -force ::m::*\n"+U),
 (0,"namespace unknown foo\nrename string {}\n"+U),
]
for x in cases:
    if isinstance(x,str): print(x); continue
    r,dt=comp(c,x[1]); print('ok ' if r==bool(x[0]) else 'BAD',r,round(dt,2),repr(x[1]),flush=True)
