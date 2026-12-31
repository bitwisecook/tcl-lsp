import subprocess,re,sys
S={'time':'time [list set d 1]','catch-time':'catch {time [list set d 1]}','sw+time':'switch $c 0 $xa 1 $xd\ntime [list set d 1]','sw+catch':'switch $c 0 $xa 1 $xd\ncatch {time [list set d 1]}','sw+catch-set':'switch $c 0 $xa 1 $xd\ncatch {set d 1}','sw+catch-foo':'switch $c 0 $xa 1 $xd\ncatch {foo}','if+catch':'if {$c} $xa\ncatch {set d 1}','eval+catch':'eval $xa\ncatch {set d 1}','catch+eval':'catch {set d 1}\neval $xa','catch-eval':'catch {eval $xa}','catch-if':'catch {if {$c} $xa}','catch-eval-list':'catch {eval [list set d 1]}','catch-switch-list':'catch {switch $c [list 0 {incr d}]}','switch-list':'switch $c [list 0 {incr d}]','concat-switch':'catch {set d 1}\nswitch $c [concat [list 0 - 1 [list incr d]]]','while':'while {$c} $xa\ncatch {set d 1}'}
D=[]
for k,t in S.items():
    for w,(p,q) in {'top':('',''),'proc':('proc go {c xa xd} {\n','\n}\ngo 0 {} {}')}.items():
        open(f'b-{k}-{w}.tcl','w').write(p+'puts $b\n'+t+q+'\n');D.append((f'{k}-{w}',t))
B=('v227','p7h','p9c','p9d','p9e');R={b:set(re.findall(r'(?m)^(?:\S*/)?b-(\S+)\.tcl:\S+ \w+ +W210 [^\n]*\bb\b',subprocess.run([f'/home/user/bin/tcl-{b}','diag','--enable','W210','--dialect','tcl8.6']+[f'b-{k}.tcl' for k,_ in D],capture_output=True,text=True).stdout)) for b in B}
print(*B)
for k,t in D:print(' '.join('warn' if k in R[b] else '  - ' for b in B),k,'|',t.replace('\n',' ; '))
