"""Class variables, properties and methods declared in several classes of one line, renamed to a name that a sister class uses.
python3 var.py SERVER 8.6 [regex]   BREAK must be 0. Through same.py: no DIFFERENT (chunk 14's 1d49c84fdb)."""
import sys,itertools;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
from renlib import add,main,NEW,P
NEW[0]=lambda f,w:[('sister','tab'),('free','zfresh')]
USE={'dict':'dict set tab k 1; puts [dict get $tab k]','set':'set tab 5; puts $tab$cnt','upvar':'upvar 0 cnt tab; incr tab; puts $tab','each':'foreach tab {a b} {puts $tab}; puts $cnt','name':'puts [info exists tab]; puts $cnt'}
SH={'two':('Alpha','Alpha'),'line':('Alpha','Beta'),'none':('Alpha','')}
for (u,b),(s,(p,q)),where,named in itertools.product(USE.items(),SH.items(),('sister','base'),('all','leaf')):
    m='    constructor {} {set cnt 3}\n    method sum {} {%s}\n'%b;x='    method other {} {return $cnt}\n'
    v=lambda n:'    variable cnt\n' if named=='all' or n else ''
    t='oo::class create Alpha {\n    variable cnt\n%s}\n'%(m if where=='base' else '')
    t+='oo::class create Beta {\n    superclass %s\n%s%s}\n'%(p,v(0),x if named=='all' else '')
    t+='oo::class create Gamma {\n%s%s%s}\n'%('    superclass %s\n'%q if q else '',v(1),m if where=='sister' else x)
    c='Gamma' if where=='sister' or q else 'Alpha'
    add(f'{u}-{s}-{where}-{named}',t+f'[{c} new] sum\n','cnt')
if __name__=='__main__':main()
