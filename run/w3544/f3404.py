# W210/T100/T101 around nested scripts (#3404 and neighbours): which builds warn, and does Tcl raise?
import subprocess,sys,re
C={
'if1':'proc p c {puts [if $c {set a 1}]; puts $a}\np 0','sw':'proc p c {puts [switch $c {1 {set a 1}}]; puts $a}\np 0','fe':'proc p c {puts [foreach x $c {set a 1}]; puts $a}\np {}','wh':'proc p c {puts [while $c {set a 1}]; puts $a}\np 0','for':'proc p c {puts [for {} $c {} {set a 1; break}]; puts $a}\np 0',
'caif':'proc p c {puts [catch {if $c {set a 1}}]; puts $a}\np 0','castop':'proc p c {puts [catch {error x; set a 1}]; puts $a}\np 0','caset':'proc p c {puts [catch {set b $a; set a 1}]}\np 0','ifelse':'proc p c {puts [if $c {set a 1} else {set a 2}]; puts $a}\np 0','ifret':'proc p c {puts [if $c {set a 1} else {return 3}]; puts $a}\np 0',
'half2':'proc p {} {set x a; puts $b; puts [if 1 $x]}\ncatch p m;puts $m','half2b':'proc p {} {puts $b; puts [if 1 {set b 1}]}\np','ieval':'interp create child\nproc p {} {interp eval child {set z 1}; puts $z}\np','ieval2':'interp create child\nproc p {} {puts [interp eval child {puts $z}]}\np','sub':'proc p {} {puts [set a 1]$a}\np','bef':'proc p {} {puts $a[set a 1]}\np',
'evif':'proc p {} {set a 1; eval [if 1 {set a $a}]}\ncatch p m; puts $m','upl':'proc p {} {uplevel 0 {set q 1}; puts $q}\np','uplif':'proc p c {uplevel 0 {if $c {set q 1}}; puts $q}\np 0','tm':'proc p {} {time {set q 1} 3; puts $q}\np','trya':'proc p {} {try {set q 1} finally {}; puts $q}\np','tryc':'proc p {} {catch {error x; set q 1}; puts $q}\np','resetd':'proc set args {uplevel 1 [linsert $args 0 ::tcl_set]}\nproc p {} {puts [catch {set b $a; set a 1}]}\n',
'tj':'set a [gets stdin]\nset c "puts $a"\ntime $c','ti':'set a [gets stdin]\ninterp create c\ninterp eval c $a','tif':'set a [gets stdin]\neval [if 1 {set a $a}]','tu':'set a [gets stdin]\nuplevel 0 $a','tca':'set a [gets stdin]\ncatch {eval $a}','tsw':'set a [gets stdin]\neval [switch x {x {set a $a}}]','taf':'set a [gets stdin]\nafter 1 $a','tpu':'set a [gets stdin]\nputs [if 1 {eval $a}]',
}
bins=sys.argv[1:]
for k,s in C.items():
    open('z4.tcl','w').write(s+'\n');r=subprocess.run(['tclsh8.6','z4.tcl'],input='list x\n',capture_output=True,text=True,timeout=10);R=[]
    for b in bins:
        o=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl8.6','z4.tcl'],capture_output=True,text=True).stdout
        R.append(','.join(f'{m[2]}@{m[1]}' for m in re.finditer(r':(\d+):\d+: \w+ +(W2[0-9]+|W14\d|T1\d\d|W101) ',o)))
    print(k,'raises' if r.returncode else 'ok','SAME' if len(set(R))==1 else 'DIFF',dict(zip(bins,R)) if len(set(R))>1 else R[0])
