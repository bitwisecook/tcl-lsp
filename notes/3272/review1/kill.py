from h2 import *
B='''foreach $v {1 2} {}
foreach "q $v" {1 2} {}
foreach [list q $v] {1 2} {}
foreach q {1 2} $v {1 2} {}
puts [foreach $v {1 2} {}]
puts [foreach "q $v" {1 2} {}]
lmap $v {1 2} {}
lmap "$v q" {1 2} {}
dict for "$v q" {1 2} {}
dict map "$v q" {1 2} {}
dict filter {1 2} script "$v q" {expr 1}
puts [dict for "$v q" {1 2} {}]
puts [dict filter {1 2} script "$v q" {expr 1}]
try {error a} on error $v {}
try {error a} on error "$v q" {}
try {error a} on error "q $v" {}
try {error a} on error [list $v] {}
try {error a} on error [lindex $v 0] {}
try {error a} on error [string trim $v] {}
puts [try {error a} on error $v {}]
puts [try {error a} on error "q $v" {}]
catch {try {error a} on error $v {}}
try {error a} on ok $v {} on error e {puts $e}
try {error a} trap NONE $v {}
try {error a} trap $c $v {}
try {error a} trap $c e {puts $e}
try {error a} on $c2 e {puts $e}
if 1 {try {error a} on error $v {}}
foreach q 1 {try {error a} on error $v {}}
unset -nocomplain $v
unset $v
puts [unset $v]
upvar 0 $v m; set m 3
puts [upvar 0 $v m]; set m 3
catch {error a} $v
catch {error a} e $v
puts [catch {error a} $v]
lassign {1 2} q $v
set z [catch {foreach $v 1 {}}]
switch 1 {1 {foreach $v 5 {}}}
switch 1 {1 {try {error a} on error $v {}}}
while 1 {try {error a} on error $v {}; break}
array set a {1 2}; array for "$v q" a {}
foreachLine $v /etc/hostname {}
try {error a} on error $v {puts [set v]}
try {error a} on error $v {set v 4}
try {error a} on error {v o} {}; puts [set $v]'''.split('\n')
A=['set v 5; puts $v','puts [set n]; set v 2','set r [if 1 {set $v 5}]','puts [catch {foo} e]$e','puts [info exists n]']
P=[]
for b in B:
    for a in A:
        i='set c NONE; set c2 error; set v n; set n 7' if 'a} on error {v o}' not in b else 'set c 1; set v n; set n 7'
        P+= [f'proc p {{}} {{\n{i}\n{b}\n{a}\n}}\nputs [catch p e]:$e\n',f'{i}\n{b}\n{a}\n']
b=sweep([(p,v) for p in P for v in (['9.1'] if 'array for' in p or 'foreachLine' in p else ['8.6'])])
seen={}
for r in b: seen.setdefault(r[1].split('set n 7\n')[1].split('\n')[0],[]).append(r)
for k,x in seen.items(): r=min(x,key=lambda r:len(r[1])); print(len(x),{y[0] for y in x},k,'|',r[1].split('\n')[-3 if r[1][0]!='p' else -4],'|',r[3],r[4],r[5],'227',r[8])
