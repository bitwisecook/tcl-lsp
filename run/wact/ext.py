"""ext: "Extract selection into proc" (and every other action) on statements that use variables without naming them, or that leave the body: J=4 python3 ext.py SERVER 8.6 [REGEX]
gen.py runs them; here a multi-line selection is asked for too. CHANGED must be 0."""
import gen,os,sys,collections,re
W={'dw':'dict with d {}','dwuse':'dict with d {incr t}','dwn':'dict with e in {}','setn':'set $n 5','incrn':'incr $n','setnn':'set [set n] 6','up1':'uplevel 0 {set t 5}','upr':'puts [uplevel 0 {set t}]','evs':'eval $s','evl':'eval [list set $n 7]','h1':'hset t 5','h1n':'hset $n 5','hr':'puts [hget t]','hu':'hup','hv':'hvar','arr':'array set A {x 9}','arrn':'array set $an {x 9}','arre':'set A($k) 4','arrr':'puts $A($k)','par':'puts [array get A]','ups':'upvar 0 t q; set q 8','upg':'upvar #0 G q; append q z','glob':'global G; append G y','nsv':'variable NV; append NV b','inf':'puts [info exists t]','infl':'puts [lsort [info locals t*]]','lvl':'puts [info level]','uns':'unset t; set t 1','unsn':'unset $n; set t 2','ret':'if {$k eq "x"} {return early}','brk':'foreach i {1 2} {if {$i==2} break; incr t}','sub':'puts [subst {$t-[incr t]}]','subn':'puts [subst "\\$$n"]','lass':'lassign {4 5} t u','rx':'regexp {x(.*)} xab -> t','scan':'scan 5 %d $n','fe':'foreach $n {1 2} {}','ctch':'catch {error boo} t','ctchn':'catch {error boo} $n','app':'append $n z; lappend L $t','tr':'trace add variable t write {apply {args {puts tr}}}; set t 3','vw':'after 1 {set ::vw 1}; vwait ::vw','expr':'set u [expr {[incr t]+$t}]','exs':'puts [expr {$n eq "t" ? [set $n] : 0}]','argsv':'puts [llength [info level 0]]','apply':'puts [apply {{n} {upvar 1 $n v; incr v}} t]','srt':'puts [lsort -command {hcmp} {b a}]','tail':'puts [hget $n][set t 4]$t','dfor':'dict for {t v} {1 2} {}','dset':'dict set d t 7; dict with d {}','lset':'lset L 0 $t','up2':'uplevel 1 {set ::zz 1}; puts $::zz','ens':'puts [namespace current]','cor':'puts [string length [info script]]'}
H='''proc fresh0 {} {}
proc hset {n v} {upvar 1 $n x; set x $v}
proc hget {n} {upvar 1 $n x; return $x}
proc hup {} {uplevel 1 {set t 55}}
proc hvar {} {upvar 1 t x; append x 0}
proc hcmp {a b} {string compare $a $b}
set G g
variable NV nv
proc fresh {} {return 1}
'''
V=float(sys.argv[2]) if len(sys.argv)>2 else 8.6;P={}
I='set t 3\nset n t\nset an A\nset k x\nset s {incr t 10}\nset d {t 5}\nset e {in {t 6}}\nset L {1 2}\nset u 0\narray set A {x 1 y 2}\n'
E='puts "end $t $u $L [array size A] $A(x) $G"\n'
ind=lambda s:''.join('  '+l+'\n' for l in s.rstrip('\n').split('\n'))
for k,w in W.items():
    w=w.replace('; ','\n') if k in('ups','upg','glob','nsv','uns','unsn','app','dset') else w
    b=I+'puts a\n'+w+'\nputs "b $t"\n'+E
    P[k+'.proc']=H+'proc p {} {\n  global G\n'+ind(b.replace('global G\n',''))+'  return $t\n}\nputs [p]\n'
    P[k+'.top']=H+(b if k!='ret' else b.replace('return early','puts r'))
    P[k+'.loop']=H+'proc p {} {\n  global G\n'+ind(I+'foreach i {1 2} {\n'+ind('puts a\n'+w.replace('global G\n','')+'\nputs "b $t"')+'}\n'+E)+'}\nputs [p]\n'
gen.P=P;old=gen.sels
def sels(t):
    """old ones, and each run of 2 or 3 whole lines after the helpers"""
    r=old(t);h=t.index('proc fresh ');L=[];o=0
    for l in t.split('\n'):
        if o>=h and l.strip():L.append((t.count('\n',0,o),len(l)-len(l.lstrip()),len(l)))
        o+=len(l)+1
    return r+[{'start':{'line':L[i][0],'character':L[i][1]},'end':{'line':L[i+m][0],'character':L[i+m][2]}} for m in(1,2) for i in range(len(L)-m)]
gen.sels=sels
if __name__=='__main__':
    src=open(gen.__file__).read();exec(compile(src[src.index("if __name__=='__main__':"):],'gen.main','exec'),dict(vars(gen),__name__='__main__',P=P,one=gen.one))
