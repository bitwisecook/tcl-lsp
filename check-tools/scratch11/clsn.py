import sys;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','Zfresh')]
C='oo::class create B {\n method sum {} {puts b}\n}\n'
P={'scr':'set scr {set r [B new]}\n','use':'proc mk {s} {eval $s; return $r}\n[mk $scr] sum\n','use2':'eval $scr\n$r sum\n','use3':'oo::class create F {\n method mk {s} {if 1 $s; return $r}\n}\nset f [F new]\nset o [$f mk $::scr]\n$o sum\n','use4':'proc go {} {\n if 1 $::scr\n $r sum\n}\ngo\n'}
S='source [file join [file dirname [info script]] lib.tcl]\n'
for u in('use','use2','use3','use4'):
    add('one-'+u,C+P['scr']+P[u],'B');add('two-'+u,'--- lib.tcl\n'+C+P['scr']+'--- main.tcl\n'+S+P[u],'B')
main()
