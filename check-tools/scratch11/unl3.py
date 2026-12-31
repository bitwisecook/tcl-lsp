exec(open('/tmp/r/unl.py').read().split("A='proc work")[0])
D='[file dirname [info script]]';H='proc setcnt {} {set ::cnt 5}\nproc go {} {foreach n work {puts [$n]}}\nproc reg n {lappend ::r $n}\nproc rr {} {foreach n $::r {puts [$n]}}\n'
F={'join':f'source [file join {D} h.tcl]','cat':f'source {D}/h.tcl','catq':f'source "{D}/h.tcl"','dirvar':f'set dir {D}\nsource $dir/h.tcl','dirvarj':f'set dir {D}\nsource [file join $dir h.tcl]','norm':f'source [file normalize [file join {D} h.tcl]]','namevar':f'set hh h.tcl\nsource [file join {D} $hh]','up':f'uplevel #0 [list source [file join {D} h.tcl]]','ns':f'namespace eval :: {{source [file join {D} h.tcl]}}','ld':f'proc ld f {{uplevel #0 [list source $f]}}\nld [file join {D} h.tcl]','if':f'if {{[info commands go] eq ""}} {{source [file join {D} h.tcl]}}','enc':f'source -encoding utf-8 [file join {D} h.tcl]','argv':'source [file join [file dirname $argv0] h.tcl]','argvn':'source [file dirname [file normalize $argv0]]/h.tcl','script':'set s [info script]\nsource [file join [file dirname $s] h.tcl]','foreach':f'foreach f {{h}} {{source [file join {D} $f.tcl]}}'}
for k,s in F.items():
    o=[]
    for nm,(b,w,h) in {'var':('set cnt 3\n@\nsetcnt\nputs $cnt\n','cnt',0),'call':('@\nproc work {} {return 1}\ngo\n','work',0),'reg':('@\nproc work {} {return 1}\nreg work\nrr\n','work',0)}.items():
        f={'h.tcl':H,'b.tcl':b.replace('@',s)};x=g['runall'](f,['b.tcl']);assert not x[0][0],x;q=[]
        for t in ['v227','p10z','f11a','f11b']:
            g['S']='/home/user/bin/tcl-lsp-server-'+t;r=g['rename'](f,['b.tcl'],[w]);j=g['judge'](f,['b.tcl'],r,[w],x,{});q.append(t+':'+''.join({'ok':'o','BREAK':'B','refused':'r','none':'-'}[v] for v in j.values()))
        o.append(nm+' '+' '.join(q))
    print(f'{k:8}',' | '.join(o),flush=True)
