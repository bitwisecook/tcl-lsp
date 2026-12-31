cd /tmp/steward-sets/run; export PATH=~/src/tcl-lsp-steward/bin:$PATH LANG=C.UTF-8 ROOT=/tmp/steward-sets J=3
(cd rep10; python3 rep.py m30 j9 | cut -c1-300); (cd rep11; python3 rep.py m30 j9 | cut -c1-300)
cat > /tmp/steward-2978/ck.tcl <<"T"
puts [catch {clock format 0 -gmt 1} m]:$m
puts [catch {clock scan "1 Jan 2000" -gmt 1} m]:$m
puts [catch {clock add 0 1 day} m]:$m
puts [clock format 86400 -gmt 1 -format {%Y-%m-%d %H:%M %a %j}]
puts [catch {clock format 0 -bogus 1} m]
puts [clock scan 2001-02-03 -format %Y-%m-%d -gmt 1]
puts [expr {[clock seconds] > 1000000000}][expr {[clock clicks] != 0}]
T
ls -d ~/src/tcl-lsp-steward/tcl/src-*/library
for v in 8.5 8.6 9.0 9.1; do for L in ~/src/tcl-lsp-steward/tcl/src-${v/./-}*/library; do [ -d $L ] || continue; T=$(tclsh$v /tmp/steward-2978/ck.tcl 2>&1 | md5sum); M=$(TCL_LIBRARY=$L tclvm-m30 --tcl-version $v /tmp/steward-2978/ck.tcl 2>&1 | md5sum); O=$(TCL_LIBRARY=$L tclvm-j9 --tcl-version $v /tmp/steward-2978/ck.tcl 2>&1 | md5sum); echo "clock $v $([ "$T" = "$M" ] && echo same || echo DIFF) old $([ "$T" = "$O" ] && echo same || echo DIFF)"; done; done
python3 - <<"P"
import sys,tempfile,os,time
sys.path.insert(0,'/tmp/steward-sets/run/wlsp')
from lsp import *
for t in ('if {$a} {puts 1} else{puts 2; puts 3} ','regsub -all , $s \\; ','x{;}'):
    s=S('m30',os.path.realpath(tempfile.mkdtemp()));s.open('a.tcl',t);s.settle('a.tcl');a=time.time();r=s.rq('textDocument/completion',{'textDocument':{'uri':s.u('a.tcl')},'position':pos(t,len(t))});print(repr(t),'dead' if s.dead else 'answered','%.2f'%(time.time()-a));s.close()
P
echo ONEEND
