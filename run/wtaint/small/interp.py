"""Scripts for an interpreter, each with input that reaches eval or expr: python3 interp.py TAG...  prints + where a T10x stands on the sink's line."""
import subprocess,sys,tempfile,os,re
P={'child-own':('interp eval $i {set x [gets stdin]; eval $x}',1),'child-own-lines':('interp eval $i {\n set x [gets stdin]\n eval $x\n}',3),'child-own-outer-clean':('set x 1\ninterp eval $i {set x [gets stdin]; eval $x}',2),'child-own-outer-taint':('set x [gets stdin]\ninterp eval $i {set x [gets stdin]; eval $x}',2),
'child-cmd-own':('$i eval {set x [gets stdin]; eval $x}',1),'self-eval':('set x [gets stdin]\ninterp eval {} {eval $x}',2),'self-expr':('set x [gets stdin]\ninterp eval {} {expr $x + 1}',2),'self-own':('interp eval {} {set x [gets stdin]; eval $x}',1),'self-lines':('set x [gets stdin]\ninterp eval {} {\n eval $x\n}',3),
'passed-list':('set x [gets stdin]\ninterp eval $i [list set x $x]\ninterp eval $i {eval $x}',3),'passed-quote':('set x [gets stdin]\ninterp eval $i "set x $x"\ninterp eval $i {eval $x}',2),'direct-list':('set x [gets stdin]\ninterp eval $i [list eval $x]',2),'direct':('set x [gets stdin]\ninterp eval $i $x',2),'direct-quote':('set x [gets stdin]\ninterp eval $i "eval $x"',2),'words':('set x [gets stdin]\ninterp eval $i eval $x',2),'cmd-direct':('set x [gets stdin]\n$i eval $x',2),
'self-subst':('set y [gets stdin]\nset z [interp eval {} {eval $y}]',2),'self-subst-set':('set y [gets stdin]\nset x [interp eval {} {set x 1; eval $y}]',2),'self-set':('set y [gets stdin]\ninterp eval {} {set x 1; eval $y}',2),'self-catch':('set y [gets stdin]\ninterp eval {} {catch {eval $y}}',2),'self-subst-catch':('set y [gets stdin]\nset z [interp eval {} {catch {eval $y}}]',2),'passed-set':('set x [gets stdin]\n$i eval [list set x $x]\n$i eval {eval $x}',3),'passed-in-proc':('proc q {i x} {\n interp eval $i [list set x $x]\n interp eval $i {eval $x}\n}\nq $i [gets stdin]',3),'back':('set y [interp eval $i {gets stdin}]\neval $y',2),'back-self':('set y [interp eval {} {gets stdin}]\neval $y',2),'plain-eval':('eval {set x [gets stdin]; eval $x}',1),'ns-eval':('namespace eval n {set x [gets stdin]; eval $x}',1)}
F={'other':('set x [gets stdin]\ninterp eval $i {set x 1; eval $x}',2),'self-clean':('set x [gets stdin]\ninterp eval {} {set x 1; eval $x}',2)}
D=tempfile.mkdtemp()
for h,Q in (('input reaches the sink',P),('it does not',F)):
    print('#',h)
    for k,(t,l) in Q.items():
        f=f'{D}/{k}.tcl';open(f,'w').write('set i [interp create]\n'+t+'\n');r=[]
        for b in sys.argv[1:]:
            o=subprocess.run([os.environ.get('BIN','/home/user/bin')+'/tcl-'+b,'diag','--dialect','tcl8.6',f],capture_output=True,text=True).stdout
            r.append(b+('+' if re.search(rf':{l+1}:\d+: \w+ +T10\d',o) else '-'))
        print(f'{k:24}',*r)
