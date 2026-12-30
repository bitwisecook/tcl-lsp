"""One variable, objects of two classes, lib.tcl holds one class: python3 small/s9.py SERVER 8.6"""
import sys,os;sys.path.insert(0,os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','zfresh')]
A='oo::class create A {\n method sum {} {puts a}\n}\n';B='oo::class create B {\n method sum {} {puts b}\n}\n'
S='source [file join [file dirname [info script]] lib.tcl]\n'
U={'destroy':'set o [A new]\n$o sum; $o destroy\nset o [B new]\nset o [A new]\n','no-destroy':'set o [A new]\n$o sum\nset o [B new]\nset o [A new]\n',
'destroy-line':'set o [A new]\n$o sum\n$o destroy\nset o [B new]\nset o [A new]\n','two':'set o [A new]\n$o sum\nset o [B new]\n$o sum\n','aba':'set o [A new]\n$o sum\nset o [B new]\n$o sum\nset o [A new]\n$o sum\n','ab':'set o [A new]\n$o sum\nset o [B new]\n'}
for n,u in U.items():
    add('two-'+n,'--- lib.tcl\n'+A+'--- main.tcl\n'+S+B+u,'sum');add('one-'+n,A+B+u,'sum')
if __name__=='__main__':main()
