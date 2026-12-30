"""Rename of a procedure called in methods, other file: python3 small/s8.py SERVER 9.0,9.1"""
import sys,os;sys.path.insert(0,os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','zfresh')]
two=lambda m:'--- lib.tcl\nproc lib {} {puts lib}\n--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n'+m
one=lambda m:'proc lib {} {puts lib}\n'+m
CM=' classmethod fresh args {return [my new]}\n'
for n,k in(('two',two),('one',one)):
    add(n+'-method',k('oo::class create D {\n method pong {} {lib}\n}\n[D new] pong\n'),'lib')
    add(n+'-cm-after',k('oo::class create D {\n method pong {} {lib}\n'+CM+'}\n[D new] pong\n'),'lib')
    add(n+'-cm-before',k('oo::class create D {\n'+CM+' method pong {} {lib}\n}\n[D new] pong\n'),'lib')
    add(n+'-in-cm',k('oo::class create D {\n classmethod fresh {} {lib}\n}\nD fresh\n'),'lib')
    add(n+'-cm-list',k('oo::class create D {\n method pong {} {lib}\n'+CM+'}\nset o [D new]\nset l [list $o pong]\n{*}$l\n'),'lib')
    add(n+'-list',k('oo::class create D {\n method pong {} {lib}\n}\nset o [D new]\nset l [list $o pong]\n{*}$l\n'),'lib')
    add(n+'-proc-list',k('proc p {} {lib}\nset l [list p]\n{*}$l\n'),'lib')
    add(n+'-private',k('oo::class create D {\n private method h {} {lib}\n method pong {} {my h}\n}\n[D new] pong\n'),'lib')
    add(n+'-init',k('oo::class create D {\n initialise {lib}\n}\nputs x\n'),'lib')
if __name__=='__main__':main()
